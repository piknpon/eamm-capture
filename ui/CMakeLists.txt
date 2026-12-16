cmake_minimum_required(VERSION 3.22)
project(eamm-capture VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 6.5 REQUIRED COMPONENTS Core Gui Quick Qml)

qt_standard_project_setup(REQUIRES 6.5)

set(CAPTURE_CORE_LIB "" CACHE FILEPATH "Path to prebuilt libcapture_core.a")
set(CAPTURE_FFI_INCLUDE "${CMAKE_SOURCE_DIR}/../crates/capture-ffi/include" CACHE PATH "Path to capture_ffi.h")

if(NOT CAPTURE_CORE_LIB)
    if(EXISTS "${CMAKE_SOURCE_DIR}/../target/release/libcapture_core.a")
        set(CAPTURE_CORE_LIB "${CMAKE_SOURCE_DIR}/../target/release/libcapture_core.a")
    elseif(EXISTS "${CMAKE_SOURCE_DIR}/../target/debug/libcapture_core.a")
        set(CAPTURE_CORE_LIB "${CMAKE_SOURCE_DIR}/../target/debug/libcapture_core.a")
    else()
        message(FATAL_ERROR "libcapture_core.a not found. Build it first with: cargo build --release -p capture-ffi")
    endif()
endif()

qt_add_executable(eamm-capture
    src/main.cpp
    src/CaptureImageProvider.h
    src/CaptureImageProvider.cpp
    src/CaptureController.h
    src/CaptureController.cpp
)

set_source_files_properties(qml/Theme.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)

qt_add_qml_module(eamm-capture
    URI EammCapture
    VERSION 1.0
    RESOURCE_PREFIX /qt/qml
    QML_FILES
        qml/Theme.qml
        qml/OverlayWindow.qml
        qml/EditorWindow.qml
        qml/components/TuiButton.qml
)

target_include_directories(eamm-capture PRIVATE
    "${CAPTURE_FFI_INCLUDE}"
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
)

target_link_libraries(eamm-capture PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Quick
    Qt6::Qml
    "${CAPTURE_CORE_LIB}"
    pthread
    dl
    m
)

install(TARGETS eamm-capture RUNTIME DESTINATION bin)
