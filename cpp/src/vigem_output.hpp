#pragma once
// vigem_output.hpp
// Wraps the ViGEmClient SDK to present a virtual Xbox 360 controller.
// Requires ViGEm Bus Driver to be installed on the system:
//   https://github.com/nefarius/ViGEmBus/releases
//
// IMPORTANT: Do NOT use Nintendo GC VID/PID (0x057E/0x0337) here.
// Windows would load Dolphin's WinUSB driver for the virtual device,
// causing repeated USB bus resets that disconnect the physical adapter.
// Using the standard Xbox 360 identity avoids this entirely.

#include <ViGEm/Client.h>
#include <stdexcept>
#include <string>

class VigemOutput {
public:
    VigemOutput() = default;
    ~VigemOutput() { Shutdown(); }

    VigemOutput(const VigemOutput&)            = delete;
    VigemOutput& operator=(const VigemOutput&) = delete;

    // Connect to ViGEm Bus and plug in a virtual Xbox 360 controller.
    // Throws std::runtime_error if ViGEm Bus is not installed or connection fails.
    void Init() {
        client_ = vigem_alloc();
        if (!client_)
            throw std::runtime_error("vigem_alloc failed");

        auto err = vigem_connect(client_);
        if (!VIGEM_SUCCESS(err)) {
            vigem_free(client_);
            client_ = nullptr;
            throw std::runtime_error(
                "vigem_connect failed – is ViGEm Bus Driver installed? "
                "https://github.com/nefarius/ViGEmBus/releases   Error: " +
                std::to_string(static_cast<int>(err)));
        }

        pad_ = vigem_target_x360_alloc();
        if (!pad_) {
            vigem_disconnect(client_);
            vigem_free(client_);
            client_ = nullptr;
            throw std::runtime_error("vigem_target_x360_alloc failed");
        }

        // Use the default Xbox 360 Wired identity (ViGEm standard).
        // Do NOT set Nintendo GC VID/PID — see header comment for why.

        err = vigem_target_add(client_, pad_);
        if (!VIGEM_SUCCESS(err)) {
            vigem_target_free(pad_);
            vigem_disconnect(client_);
            vigem_free(client_);
            client_ = nullptr; pad_ = nullptr;
            throw std::runtime_error(
                "vigem_target_add failed: " + std::to_string(static_cast<int>(err)));
        }
    }

    bool IsReady() const { return client_ != nullptr && pad_ != nullptr; }

    // Push a new state to the virtual controller.
    void Update(const XUSB_REPORT& report) {
        vigem_target_x360_update(client_, pad_, report);
    }

    void Shutdown() {
        if (pad_) {
            vigem_target_remove(client_, pad_);
            vigem_target_free(pad_);
            pad_ = nullptr;
        }
        if (client_) {
            vigem_disconnect(client_);
            vigem_free(client_);
            client_ = nullptr;
        }
    }

private:
    PVIGEM_CLIENT client_ = nullptr;
    PVIGEM_TARGET pad_    = nullptr;
};
