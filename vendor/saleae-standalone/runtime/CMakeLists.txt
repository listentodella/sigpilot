cmake_minimum_required(VERSION 3.18)

project(saleae_compat_runtime LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")
set(CMAKE_ARCHIVE_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")

if(APPLE AND NOT CMAKE_OSX_ARCHITECTURES)
    set(CMAKE_OSX_ARCHITECTURES "${CMAKE_SYSTEM_PROCESSOR}" CACHE STRING "Target architecture" FORCE)
endif()

set(SALEAE_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/..")
set(SIGPILOT_REPO_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../..")
set(SIGPILOT_FIRST_PARTY_ANALYZERS_ROOT "${SIGPILOT_REPO_ROOT}/native/analyzers")
set(SALEAE_SDK_ROOT "${SALEAE_ROOT}/sdk/AnalyzerSDK")
set(SALEAE_TESTLIB_ROOT "${SALEAE_SDK_ROOT}/testlib")

# Configure can run multiple times during resource preparation. Do not touch
# generated C++ when its content is unchanged: that needlessly relinks plugins.
function(write_if_changed path content)
    if(EXISTS "${path}")
        file(READ "${path}" previous)
        if(previous STREQUAL content)
            return()
        endif()
    endif()
    file(WRITE "${path}" "${content}")
endfunction()

file(READ "${SALEAE_TESTLIB_ROOT}/MockResults.cpp" MOCK_RESULTS_SOURCE)
string(REPLACE
    "Frame::Frame()\n{\n}"
    "Frame::Frame()\n    : mStartingSampleInclusive(0), mEndingSampleInclusive(0), mData1(0), mData2(0), mType(0), mFlags(0)\n{\n}"
    MOCK_RESULTS_SOURCE
    "${MOCK_RESULTS_SOURCE}"
)
write_if_changed("${CMAKE_CURRENT_BINARY_DIR}/MockResultsCompat.cpp" "${MOCK_RESULTS_SOURCE}")

# The testlib hardcodes Analyzer::GetTriggerSample() to 2, but analyzers use it
# to render timestamps relative to the trigger, so every exported timestamp came
# out offset. Redirect it to our own value (0 == no trigger) instead of editing
# the vendored source. See cpp/compat_internal.hpp for the full reasoning.
file(READ "${SALEAE_TESTLIB_ROOT}/AnalyzerStubs.cpp" ANALYZER_STUBS_SOURCE)
string(REPLACE
    "U64 Analyzer::GetTriggerSample()\n{\n    return 2;\n}"
    "U64 Analyzer::GetTriggerSample()\n{\n    return SaleaeCompat::TriggerSample();\n}"
    ANALYZER_STUBS_SOURCE
    "${ANALYZER_STUBS_SOURCE}"
)
string(REPLACE
    "#include \"TestAnalyzerData.h\""
    "#include \"TestAnalyzerData.h\"\n#include \"compat_internal.hpp\""
    ANALYZER_STUBS_SOURCE
    "${ANALYZER_STUBS_SOURCE}"
)
write_if_changed("${CMAKE_CURRENT_BINARY_DIR}/AnalyzerStubsCompat.cpp" "${ANALYZER_STUBS_SOURCE}")

add_library(saleae_compat SHARED
    "${CMAKE_CURRENT_BINARY_DIR}/AnalyzerStubsCompat.cpp"
    "${SALEAE_TESTLIB_ROOT}/HelperStubs.cpp"
    "${SALEAE_TESTLIB_ROOT}/MockChannelData.cpp"
    "${CMAKE_CURRENT_BINARY_DIR}/MockResultsCompat.cpp"
    "${SALEAE_TESTLIB_ROOT}/SettingsStubs.cpp"
    "${SALEAE_TESTLIB_ROOT}/StreamHelpers.cpp"
    cpp/compat_extensions.cpp
    cpp/runtime_c_api.cpp
    cpp/simulation_compat.cpp
)
set_target_properties(saleae_compat PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib"
    ARCHIVE_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")
target_compile_definitions(saleae_compat
    PUBLIC LOGIC2
    PRIVATE SALEAE_COMPAT_BUILD)
target_include_directories(saleae_compat
    PUBLIC
        "${CMAKE_CURRENT_SOURCE_DIR}/include"
        "${SALEAE_SDK_ROOT}/include"
    PRIVATE
        "${SALEAE_TESTLIB_ROOT}"
        "${CMAKE_CURRENT_SOURCE_DIR}/cpp"
)
if(WIN32)
    set_target_properties(saleae_compat PROPERTIES WINDOWS_EXPORT_ALL_SYMBOLS ON)
    # WINDOWS_EXPORT_ALL_SYMBOLS is implemented only for MS-compatible tools
    # (per the CMake property docs), so MinGW links ignore it and the DLL ends
    # up exporting nothing beyond the explicit dllexport C API. Unix hosts
    # export every global symbol by default, which is what saleae_compat_tests
    # and the sidecar rely on for AnalyzerTest:: symbols. Ask the GNU linker
    # directly so Windows behaves like the Unix hosts.
    # --exclude-libs keeps the statically linked runtime archives (libgcc,
    # libstdc++, mingwwex) out of the export table: re-exporting them would
    # put import stubs such as _Unwind_Resume into the import library, which
    # then collides with the analyzer plugins' own static runtime copies.
    if(MINGW)
        target_link_options(saleae_compat PRIVATE
            "-Wl,--export-all-symbols" "-Wl,--exclude-libs,ALL")
    endif()
elseif(APPLE)
    set_target_properties(saleae_compat PROPERTIES BUILD_RPATH "@loader_path")
else()
    set_target_properties(saleae_compat PROPERTIES BUILD_RPATH "$ORIGIN")
endif()
target_link_libraries(saleae_compat PRIVATE ${CMAKE_DL_LIBS})

add_library(Saleae::AnalyzerSDK ALIAS saleae_compat)

# Compatibility-runtime regression tests. These pin behaviour that we replace
# for the closed original, so a silent drift shows up as a failing test rather
# than as a subtly wrong decode. Run with: ctest --test-dir <build dir>
enable_testing()
add_executable(saleae_compat_tests cpp/test_pulse_width.cpp)
set_target_properties(saleae_compat_tests PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")
target_include_directories(saleae_compat_tests PRIVATE "${SALEAE_TESTLIB_ROOT}")
target_link_libraries(saleae_compat_tests PRIVATE saleae_compat)
add_test(NAME pulse_width COMMAND saleae_compat_tests)

set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")

set(SALEAE_ANALYZER_CATALOG
    "async-rgb-led-analyzer|async_rgb_led_analyzer"
    "atmel-swi-analyzer|atmel_swi_analyzer"
    "biss-analyzer|biss_analyzer"
    "can-analyzer|can_analyzer"
    "dmx-512-analyzer|dmx_512_analyzer"
    "hd44780-analyzer|hd44780_analyzer"
    "hdlc-analyzer|hdlc_analyzer"
    "hdmi-cec-analyzer|hdmi_cec_analyzer"
    "i2c-analyzer|i2c_analyzer"
    "i3c-analyzer|i3c_analyzer"
    "i2s-analyzer|i2s_analyzer"
    "jtag-analyzer|jtag_analyzer"
    "lin-analyzer|lin_analyzer"
    "manchester-analyzer|manchester_analyzer"
    "mcs04-analyzer|mcs04_analyzer"
    "mdio-analyzer|mdio_analyzer"
    "midi-analyzer|midi_analyzer"
    "modbus-analyzer|modbus_analyzer"
    "one-wire-analyzer|one_wire_analyzer"
    "ps2-keyboard-analyzer|ps2_keyboard_analyzer"
    "serial-analyzer|serial_analyzer"
    "simple-parallel-analyzer|simple_parallel_analyzer"
    "smbus-analyzer|smbus_analyzer"
    "spi-analyzer|spi_analyzer"
    "swd-analyzer|swd_analyzer"
    "unio-analyzer|unio_analyzer"
    "usb-analyzer|usb_analyzer"
)

set(SALEAE_ANALYZERS "all" CACHE STRING
    "Semicolon-separated analyzer directory names without -analyzer, or 'all'")
set_property(CACHE SALEAE_ANALYZERS PROPERTY STRINGS all i2c spi serial can lin)

if(SALEAE_ANALYZERS STREQUAL "all")
    set(SALEAE_SELECTED_ANALYZERS ${SALEAE_ANALYZER_CATALOG})
else()
    set(SALEAE_SELECTED_ANALYZERS)
    foreach(ANALYZER_NAME IN LISTS SALEAE_ANALYZERS)
        set(ANALYZER_FOUND FALSE)
        foreach(ANALYZER_ENTRY IN LISTS SALEAE_ANALYZER_CATALOG)
            string(REPLACE "|" ";" ANALYZER_PARTS "${ANALYZER_ENTRY}")
            list(GET ANALYZER_PARTS 0 ANALYZER_DIRECTORY)
            string(REGEX REPLACE "-analyzer$" "" ANALYZER_SHORT_NAME "${ANALYZER_DIRECTORY}")
            if(ANALYZER_NAME STREQUAL ANALYZER_SHORT_NAME OR
               ANALYZER_NAME STREQUAL ANALYZER_DIRECTORY)
                list(APPEND SALEAE_SELECTED_ANALYZERS "${ANALYZER_ENTRY}")
                set(ANALYZER_FOUND TRUE)
                break()
            endif()
        endforeach()
        if(NOT ANALYZER_FOUND)
            message(FATAL_ERROR "Unknown analyzer '${ANALYZER_NAME}'")
        endif()
    endforeach()
endif()

install(TARGETS saleae_compat
    LIBRARY DESTINATION Analyzers
    RUNTIME DESTINATION Analyzers
)
install(FILES include/saleae_compat.h DESTINATION include)

foreach(ANALYZER_ENTRY IN LISTS SALEAE_SELECTED_ANALYZERS)
    string(REPLACE "|" ";" ANALYZER_PARTS "${ANALYZER_ENTRY}")
    list(GET ANALYZER_PARTS 0 ANALYZER_DIRECTORY)
    list(GET ANALYZER_PARTS 1 ANALYZER_TARGET)
    if(EXISTS "${SIGPILOT_FIRST_PARTY_ANALYZERS_ROOT}/${ANALYZER_DIRECTORY}/CMakeLists.txt")
        set(ANALYZER_SOURCE_DIR "${SIGPILOT_FIRST_PARTY_ANALYZERS_ROOT}/${ANALYZER_DIRECTORY}")
    else()
        set(ANALYZER_SOURCE_DIR "${SALEAE_ROOT}/analyzers/${ANALYZER_DIRECTORY}")
    endif()
    add_subdirectory(
        "${ANALYZER_SOURCE_DIR}"
        "${ANALYZER_DIRECTORY}"
    )
    set_target_properties(${ANALYZER_TARGET} PROPERTIES
        RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib"
        LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib"
    )
    if(APPLE)
        set_target_properties(${ANALYZER_TARGET} PROPERTIES
            BUILD_RPATH "@loader_path"
            INSTALL_RPATH "@loader_path")
    elseif(UNIX)
        set_target_properties(${ANALYZER_TARGET} PROPERTIES
            BUILD_RPATH "$ORIGIN"
            INSTALL_RPATH "$ORIGIN")
    endif()
    if(EXISTS "${ANALYZER_SOURCE_DIR}/LICENSE")
        install(FILES "${ANALYZER_SOURCE_DIR}/LICENSE"
            DESTINATION "licenses/${ANALYZER_DIRECTORY}"
        )
    endif()
endforeach()
