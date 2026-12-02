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

# Pass version to the preprocessor
target_compile_definitions(skilzz_gc_driver PRIVATE
    GC_DRIVER_VERSION="1.0.0"
)

# ── Unit tests (portable — no ViGEm dependency) ─────────────────────────────
enable_testing()

add_executable(gc_mapping_tests test/test_gc_mapping.cpp)
target_compile_features(gc_mapping_tests PRIVATE cxx_std_17)
# The tests include the real gc_mapping.hpp (on Windows that pulls in ViGEm).
target_include_directories(gc_mapping_tests PRIVATE
    src
    ${vigemclient_SOURCE_DIR}/include
)
if(MSVC)
    target_compile_options(gc_mapping_tests PRIVATE /W4)
else()
    target_compile_options(gc_mapping_tests PRIVATE -Wall -Wextra -Werror)
endif()

add_test(NAME gc_mapping_tests COMMAND gc_mapping_tests)
