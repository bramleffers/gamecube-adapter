//! main.rs  —  Skilzz GameCube USB Adapter driver
//!
//! Usage:
//!   skilzz_gc_driver             normal mode  – runs until Ctrl-C
//!   skilzz_gc_driver --test      test mode    – prints raw HID bytes to console
//!   skilzz_gc_driver --gui       GUI mode     – opens live controller visualizer
//!
//! Platform support:
//!   Windows  – virtual Xbox 360 controller via ViGEm Bus
//!   Linux    – virtual gamepad via uinput kernel module
//!   macOS    – HID reading + GUI work; virtual output not yet implemented
//!
//! Hardware:
//!   Gamecube USB Adaptor  VID_0B43 / PID_0005

mod hid_reader;
mod gc_mapping;
mod output;
mod gui;
mod gc_drawing;
mod gc_shapes;
mod rumble;

use std::{
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    thread,
    time::{Duration, Instant},
};
use hid_reader::{HidReader, GcRawReport, Poll, GC_VID, GC_PID};
use rumble::{PadTest, RumbleShared, RumbleSync, Ticker};
use gc_mapping::{gc_btn, map_gc_to_gamepad, print_report};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let test_mode = args.iter().any(|a| a == "--test");
    let gui_mode  = args.iter().any(|a| a == "--gui");

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("skilzz_gc_driver {}", VERSION);
        return;
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("Skilzz GameCube USB Adapter Driver v{}", VERSION);
        println!();
        println!("USAGE:");
        println!("  skilzz_gc_driver [OPTIONS]");
        println!();
        println!("OPTIONS:");
        println!("  --test       Print raw HID reports to stdout (no virtual gamepad)");
        println!("  --gui        Open live controller visualizer");
        println!("  --version    Print version and exit");
        println!("  --help       Print this help message");
        return;
    }

    println!("==============================================");
    println!("  Skilzz GameCube USB Adapter Driver v{}", VERSION);
    println!("  VID_{:04X} / PID_{:04X}", GC_VID, GC_PID);
    if test_mode { println!("  [TEST MODE – printing raw HID reports]"); }
    if gui_mode  { println!("  [GUI MODE  – opening visualizer]"); }
    println!("==============================================\n");

    if gui_mode {
        run_gui();
        return;
    }

    // ── Virtual gamepad (skip in test mode) ───────────────────────────────────
    let mut gamepad_out = if !test_mode {
        match output::create() {
            Ok(o) => {
                println!("[OK] Virtual gamepad connected.");
                Some(o)
            }
            Err(e) => {
                eprintln!("[FATAL] {}", e);
                std::process::exit(1);
            }
        }
    } else {
        None
    };

    // ── Ctrl-C handler ────────────────────────────────────────────────────────
    let running = Arc::new(AtomicBool::new(true));
    let r = running.clone();
    ctrlc::set_handler(move || {
        println!("\n[--] Ctrl-C received, shutting down...");
        r.store(false, Ordering::SeqCst);
    }).expect("Error setting Ctrl-C handler");

    // ── HID reader ────────────────────────────────────────────────────────────
    let reader = match HidReader::new() {
        Ok(r) => r,
        Err(e) => { eprintln!("[FATAL] HidApi init: {}", e); std::process::exit(1); }
    };

    // ── Main loop ─────────────────────────────────────────────────────────────
    while running.load(Ordering::SeqCst) {
        println!("[...] Waiting for adapter (VID_{:04X}/PID_{:04X})...", GC_VID, GC_PID);

        let device = loop {
            if !running.load(Ordering::SeqCst) { return; }
            match reader.open() {
                Ok(d)  => break d,
                Err(_) => thread::sleep(Duration::from_millis(1000)),
            }
        };
        println!("[OK] Adapter connected.");
        let mut rumble = RumbleSync::default();
        let mut ticker = Ticker::new();

        loop {
            if !running.load(Ordering::SeqCst) {
                rumble.stop(&device); // never leave the motor running
                return;
            }
            match HidReader::poll_report(&device, ticker.wait_ms()) {
                Poll::Report(report) => {
                    if test_mode {
                        print_report(&report);
                    } else if let Some(ref mut out) = gamepad_out {
                        let state = map_gc_to_gamepad(&report);
                        if let Err(e) = out.update(&state) {
                            eprintln!("[!!] Output error: {}", e);
                        }
                    }
                }
                Poll::Idle => {}
                Poll::Disconnected => {
                    println!("[!!] Adapter disconnected.");
                    break;
                }
            }
            // Rumble on a steady clock: the adapter goes quiet when input is idle.
            if ticker.due() {
                if let Some(ref out) = gamepad_out {
                    rumble.apply(&device, out.rumble_level());
                }
            }
        }
    }

    println!("[--] Driver stopped.");
}

// ── GUI mode ──────────────────────────────────────────────────────────────────
fn run_gui() {
    let state     = Arc::new(Mutex::new(GcRawReport::default()));
    let connected = Arc::new(AtomicBool::new(false));
    let running   = Arc::new(AtomicBool::new(true));
    // Rumble: game level (thread B) + GUI test level (window) → motor (thread A).
    let rumble_shared = Arc::new(RumbleShared::default());

    // Thread A: HID reader → shared state; also drives the rumble motor
    let hid_thread = {
        let state     = Arc::clone(&state);
        let connected = Arc::clone(&connected);
        let running   = Arc::clone(&running);
        let rumble_shared = Arc::clone(&rumble_shared);
        thread::spawn(move || {
            let reader = match HidReader::new() {
                Ok(r) => r,
                Err(e) => { eprintln!("[FATAL] HidApi init: {}", e); return; }
            };
            while running.load(Ordering::SeqCst) {
                connected.store(false, Ordering::SeqCst);
                eprintln!("[...] Waiting for adapter...");
                let device = loop {
                    if !running.load(Ordering::SeqCst) { return; }
                    match reader.open() {
                        Ok(d)  => break d,
                        Err(_) => thread::sleep(Duration::from_millis(1000)),
                    }
                };
                connected.store(true, Ordering::SeqCst);
                eprintln!("[OK] Adapter connected.");
                let mut rumble = RumbleSync::default();
                let mut pad_test = PadTest::default();
                let mut ticker = Ticker::new();
                let mut report = GcRawReport::default();
                loop {
                    if !running.load(Ordering::SeqCst) {
                        rumble.stop(&device); // never leave the motor running
                        rumble_shared.motor_on.store(false, Ordering::Relaxed);
                        return;
                    }
                    match HidReader::poll_report(&device, ticker.wait_ms()) {
                        Poll::Report(r) => {
                            report = r;
                            *state.lock().unwrap() = r;
                        }
                        Poll::Idle => {} // no change since the last report
                        Poll::Disconnected => {
                            eprintln!("[!!] Adapter disconnected.");
                            rumble_shared.pad.store(0, Ordering::Relaxed);
                            connected.store(false, Ordering::SeqCst);
                            break;
                        }
                    }
                    // Steady 125 Hz, whether or not the adapter sent anything.
                    if ticker.due() {
                        let held = |bit: u8| (report.buttons >> bit) & 1 == 1;
                        // A trigger counts as held when clicked or pressed most of the way.
                        pad_test.update(
                            &rumble_shared,
                            held(gc_btn::A),
                            held(gc_btn::L_DIG) || report.l_trigger >> 4 >= 12,
                            held(gc_btn::R_DIG) || report.l_trigger & 0x0F >= 12,
                            Instant::now(),
                        );
                        let on = rumble.apply(&device, rumble_shared.level());
                        rumble_shared.record(on);
                    }
                }
            }
        })
    };

    // Thread B: virtual gamepad output (non-fatal if unavailable)
    {
        let state   = Arc::clone(&state);
        let running = Arc::clone(&running);
        let rumble_shared = Arc::clone(&rumble_shared);
        thread::spawn(move || {
            let mut out = match output::create() {
                Ok(o) => { eprintln!("[OK] Virtual gamepad connected."); o }
                Err(e) => {
                    eprintln!("[WARN] Virtual gamepad unavailable:\n       {}", e);
                    return;
                }
            };
            while running.load(Ordering::SeqCst) {
                let report = *state.lock().unwrap();
                let gs = map_gc_to_gamepad(&report);
                let _ = out.update(&gs);
                rumble_shared.game.store(out.rumble_level(), Ordering::Relaxed);
                thread::sleep(Duration::from_millis(8)); // ~125 Hz
            }
        });
    }

    // Main thread: eframe window (must run on main thread on Windows/macOS)
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([820.0, 540.0])
            .with_resizable(true)
            .with_title("Skilzz GameCube Controller"),
        ..Default::default()
    };

    eframe::run_native(
        "Skilzz GameCube Controller",
        options,
        Box::new({
            let state     = Arc::clone(&state);
            let connected = Arc::clone(&connected);
            let rumble_shared = Arc::clone(&rumble_shared);
            move |_cc| Ok(Box::new(gui::GcVisualizerApp::new(state, connected, rumble_shared)) as Box<dyn eframe::App>)
        }),
    ).expect("eframe window error");

    // Let the HID thread switch the motor off before the process exits.
    running.store(false, Ordering::SeqCst);
    let _ = hid_thread.join();
}
