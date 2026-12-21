include(FetchContent)

# Reuse Saleae::AnalyzerSDK when built as part of SigPilot's saleae_compat
# runtime (which defines the ALIAS target before calling add_subdirectory).
if(NOT TARGET Saleae::AnalyzerSDK)
    # Standalone builds (e.g. for official Logic 2 Custom LLA) can point at the
    # vendored SDK or override with -DI3C_ANALYZER_SDK_DIR=/path/to/AnalyzerSDK.
    set(_i3c_sdk_default "${PROJECT_SOURCE_DIR}/../../../vendor/saleae-standalone/sdk/AnalyzerSDK")
    set(I3C_ANALYZER_SDK_DIR "${_i3c_sdk_default}" CACHE PATH "Saleae AnalyzerSDK directory")

    if(EXISTS "${I3C_ANALYZER_SDK_DIR}/AnalyzerSDKConfig.cmake")
        include("${I3C_ANALYZER_SDK_DIR}/AnalyzerSDKConfig.cmake")
    else()
        message(STATUS "Saleae AnalyzerSDK not found at ${I3C_ANALYZER_SDK_DIR}; fetching it from GitHub")
        FetchContent_Declare(
            analyzersdk
            GIT_REPOSITORY https://github.com/saleae/AnalyzerSDK.git
            GIT_TAG master
            GIT_SHALLOW TRUE
            GIT_PROGRESS TRUE
        )
        FetchContent_GetProperties(analyzersdk)
        if(NOT analyzersdk_POPULATED)
            FetchContent_Populate(analyzersdk)
        endif()
        include("${analyzersdk_SOURCE_DIR}/AnalyzerSDKConfig.cmake")
    endif()
endif()
