cmake_minimum_required(VERSION 3.20)
project(skilzz_gc_driver CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# ── ViGEmClient (fetched from GitHub) ─────────────────────────────────────────
include(FetchContent)
FetchContent_Declare(
    ViGEmClient
    GIT_REPOSITORY https://github.com/nefarius/ViGEmClient.git
    GIT_TAG        v1.21.442.0
)
FetchContent_MakeAvailable(ViGEmClient)

# ── Executable ────────────────────────────────────────────────────────────────
add_executable(skilzz_gc_driver
    src/main.cpp
)

target_include_directories(skilzz_gc_driver PRIVATE
    src
    ${vigemclient_SOURCE_DIR}/include
)

target_link_libraries(skilzz_gc_driver PRIVATE
    ViGEmClient
    hid          # Windows HID API  (Windows SDK)
    setupapi     # SetupDI API      (Windows SDK)
)

# Windows subsystem: use CONSOLE for debug, WINDOWS for silent tray mode
set_target_properties(skilzz_gc_driver PROPERTIES
    WIN32_EXECUTABLE FALSE   # keep console output during development
)

# Compiler warnings
if(MSVC)
    target_compile_options(skilzz_gc_driver PRIVATE /W4 /WX-)
else()
    target_compile_options(skilzz_gc_driver PRIVATE -Wall -Wextra)
endif()
