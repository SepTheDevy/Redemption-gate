# CMake toolchain file for the crates built with CMake (SDL) on Windows.
# Rust links the static MSVC runtime (+crt-static). SDL requires CMake 3.16+, so policy CMP0091 picks the runtime and
# defaults to the DLL one (/MD), overriding the -MT the cc crate passes. Select the static runtime here instead.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")
