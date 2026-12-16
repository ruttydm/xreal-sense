cmake_minimum_required(VERSION 3.21)
project(xreal-panel VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Network)
find_package(LayerShellQt QUIET)

qt_standard_project_setup(REQUIRES 6.5)

# ---- 1. Standalone XREAL Control Panel (`xreal-panel`) ----
qt_add_executable(xreal-panel
    src/main.cpp
    src/backend.h
    src/backend.cpp
)

qt_add_qml_module(xreal-panel
    URI XrealPanel
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/Card.qml
        qml/ToggleRow.qml
        qml/SegmentedBar.qml
        qml/StepSlider.qml
        qml/ActionButton.qml
)

target_link_libraries(xreal-panel
    PRIVATE
        Qt6::Core
        Qt6::Gui
        Qt6::Qml
        Qt6::Quick
        Qt6::QuickControls2
        Qt6::Network
)

# ---- 2. Head-Tracked 3D Parallax Desktop Layer (`xreal-parallax`) ----
if(LayerShellQt_FOUND)
    qt_add_executable(xreal-parallax
        parallax/main.cpp
        parallax/parallax_backend.h
        parallax/parallax_backend.cpp
    )

    qt_add_qml_module(xreal-parallax
        URI XrealParallax
        VERSION 1.0
        QML_FILES
            parallax/ParallaxView.qml
            parallax/StereoTestView.qml
    )

    target_link_libraries(xreal-parallax
        PRIVATE
            Qt6::Core
            Qt6::Gui
            Qt6::Qml
            Qt6::Quick
            Qt6::Network
            LayerShellQt::Interface
    )
endif()
