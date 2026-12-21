cmake_minimum_required(VERSION 3.11)

project(i3c_analyzer LANGUAGES CXX)

# Logic 2 loads analyzers as shared modules. Keep the code portable across
# macOS (arm64/x86_64), Linux and Windows and use the SDK's C ABI boundary.
add_definitions(-DLOGIC2)
set(CMAKE_OSX_DEPLOYMENT_TARGET "10.14" CACHE STRING "Minimum supported macOS version" FORCE)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
set(CMAKE_CXX_STANDARD 11)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

set(CMAKE_MODULE_PATH "${PROJECT_SOURCE_DIR}/cmake")
include(ExternalAnalyzerSDK)

set(SOURCES
    src/I3CAnalyzer.cpp
    src/I3CAnalyzer.h
    src/I3CAnalyzerResults.cpp
    src/I3CAnalyzerResults.h
    src/I3CAnalyzerSettings.cpp
    src/I3CAnalyzerSettings.h
    src/I3CSimulationDataGenerator.cpp
    src/I3CSimulationDataGenerator.h
)

add_library(i3c_analyzer MODULE ${SOURCES})
target_link_libraries(i3c_analyzer PRIVATE Saleae::AnalyzerSDK)
target_compile_features(i3c_analyzer PRIVATE cxx_std_11)

if(MSVC)
    target_compile_options(i3c_analyzer PRIVATE /W4)
else()
    target_compile_options(i3c_analyzer PRIVATE -Wall -Wextra -Wpedantic)
endif()

set(ANALYZER_DESTINATION "Analyzers")
set_target_properties(i3c_analyzer PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/${ANALYZER_DESTINATION}"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/${ANALYZER_DESTINATION}"
)
if(NOT WIN32)
    set_target_properties(i3c_analyzer PROPERTIES PREFIX "lib")
    if(APPLE)
        set_target_properties(i3c_analyzer PROPERTIES SUFFIX ".so")
    endif()
endif()

install(TARGETS i3c_analyzer
    RUNTIME DESTINATION ${ANALYZER_DESTINATION}
    LIBRARY DESTINATION ${ANALYZER_DESTINATION}
)
