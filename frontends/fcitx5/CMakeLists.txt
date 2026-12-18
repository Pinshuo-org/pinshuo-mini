# Pinshuo mini's fcitx5 frontend: a Rust cdylib (core/, pinshuo-fcitx5-core) plus the thinnest possible C++ shell (src/, one plugin library).
# No dependency on gRPC or protobuf: they live on the Rust side (statically linked into the cdylib).
# Built and tested in a container: tests/run-in-container.sh (see README.md).
cmake_minimum_required(VERSION 3.18)
project(pinshuo_mini_fcitx5 VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
# The shell's symbols are not exported (the FCITX_ADDON_FACTORY entry point is the exception).
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)

# CMAKE_INSTALL_LIBDIR and CMAKE_INSTALL_DATADIR come from here. Without them, the install directories below would become absolute paths (/fcitx5/...) and install into the filesystem root.
include(GNUInstallDirs)

option(PINSHUO_BUILD_TESTS "Build the test harnesses (and the fake Gateway they use)" ON)
# shell-harness calls one function that the core exports extra (the test-hooks feature). The installed package does not include it.
option(PINSHUO_TEST_HOOKS "Build the core with the test-hooks feature (needed by shell-harness)" ${PINSHUO_BUILD_TESTS})

find_package(PkgConfig REQUIRED)
# The shell uses CommonCandidateList::setCursorIndex and EventDispatcher::scheduleWithContext, which first appeared in fcitx5 5.1.9; older versions do not compile.
pkg_check_modules(FCITX5CORE REQUIRED IMPORTED_TARGET Fcitx5Core>=5.1.9)
find_program(CARGO cargo REQUIRED)

# ---- Rust core: libpinshuo_mini_fcitx5_core.so (and the fake Gateway for tests) ----
# cargo runs in the workspace (../..): the core is built on frontends/core and the protocol crate. The target directory is in the build tree.
# --locked: Cargo.lock decides the versions (reproducible; the build never changes it).
if(CMAKE_BUILD_TYPE MATCHES "^(Release|RelWithDebInfo|MinSizeRel)$")
    set(PINSHUO_CARGO_PROFILE release)
    set(PINSHUO_CARGO_FLAGS --release)
else()
    set(PINSHUO_CARGO_PROFILE debug)
    set(PINSHUO_CARGO_FLAGS)
endif()
set(PINSHUO_CARGO_DIR "${CMAKE_CURRENT_BINARY_DIR}/cargo")
set(PINSHUO_CORE_LIBRARY "${PINSHUO_CARGO_DIR}/${PINSHUO_CARGO_PROFILE}/libpinshuo_mini_fcitx5_core.so")
set(PINSHUO_FAKE_GATEWAY "${PINSHUO_CARGO_DIR}/${PINSHUO_CARGO_PROFILE}/pinshuo-fcitx5-fake-gateway")
set(PINSHUO_CARGO_PACKAGES -p pinshuo-fcitx5-core)
if(PINSHUO_TEST_HOOKS)
    list(APPEND PINSHUO_CARGO_FLAGS --features pinshuo-fcitx5-core/test-hooks)
endif()
set(PINSHUO_CARGO_OUTPUTS "${PINSHUO_CORE_LIBRARY}")
if(PINSHUO_BUILD_TESTS)
    list(APPEND PINSHUO_CARGO_PACKAGES -p pinshuo-fcitx5-fake-gateway)
    list(APPEND PINSHUO_CARGO_OUTPUTS "${PINSHUO_FAKE_GATEWAY}")
endif()
add_custom_target(pinshuo_rust ALL
    COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${PINSHUO_CARGO_DIR}
            ${CARGO} build --locked ${PINSHUO_CARGO_FLAGS} ${PINSHUO_CARGO_PACKAGES}
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/../.."
    BYPRODUCTS ${PINSHUO_CARGO_OUTPUTS}
    USES_TERMINAL
    COMMENT "cargo build pinshuo-fcitx5-core")
add_library(pinshuo_mini_fcitx5_core SHARED IMPORTED)
set_target_properties(pinshuo_mini_fcitx5_core PROPERTIES
    IMPORTED_LOCATION "${PINSHUO_CORE_LIBRARY}"
    IMPORTED_SONAME libpinshuo_mini_fcitx5_core.so
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/core/include")
add_dependencies(pinshuo_mini_fcitx5_core pinshuo_rust)

# ---- C++ shell: one plugin library, no logic (src/) ----
add_library(pinshuo_mini SHARED src/pinyin.cpp src/shell.cpp)
target_link_libraries(pinshuo_mini PRIVATE pinshuo_mini_fcitx5_core PkgConfig::FCITX5CORE)
set_target_properties(pinshuo_mini PROPERTIES OUTPUT_NAME pinshuo-mini INSTALL_RPATH "$ORIGIN")

# The plugin conf. The copy in the build tree points at the library by absolute path (tests load from there); the installed copy uses the form where fcitx5 finds the library in its own library directory.
# Category=InputMethod in pinshuo-mini.conf makes fcitx5 treat the plugin as an input method: it calls listInputMethods() on the plugin, so the plugin class must inherit
# InputMethodEngine(V2) (see src/pinyin.cpp). inputmethod/pinshuo-mini.conf is the input method entry itself; without it, the plugin is only listed as a plugin.
set(PINSHUO_ADDON_LIBRARY "${CMAKE_CURRENT_BINARY_DIR}/libpinshuo-mini")
configure_file(src/pinshuo-mini.conf.in "${CMAKE_CURRENT_BINARY_DIR}/pinshuo-mini.conf" @ONLY)
set(PINSHUO_ADDON_LIBRARY "libpinshuo-mini")
configure_file(src/pinshuo-mini.conf.in "${CMAKE_CURRENT_BINARY_DIR}/install/pinshuo-mini.conf" @ONLY)
configure_file(src/pinshuo-mini-im.conf "${CMAKE_CURRENT_BINARY_DIR}/inputmethod/pinshuo-mini.conf" COPYONLY)
configure_file(src/pinshuo-mini-im.conf "${CMAKE_CURRENT_BINARY_DIR}/install/inputmethod/pinshuo-mini.conf" COPYONLY)

# The core library is installed in fcitx5's library directory, and the plugin library's RPATH is $ORIGIN, so they find each other.
install(PROGRAMS "${PINSHUO_CORE_LIBRARY}" DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
install(TARGETS pinshuo_mini LIBRARY DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/install/pinshuo-mini.conf" DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/addon")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/install/inputmethod/pinshuo-mini.conf" DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/inputmethod")
install(FILES icons/pinshuo-mini.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps")

# ---- RPM: one package pinshuo-mini-fcitx5 (core library, plugin library, two confs, icon) ----
# Shared library dependencies (fcitx5 libraries, libc and so on; gRPC is statically linked into the Rust core) are computed automatically by rpmbuild from the ELF files, not written by hand here.
# Build: cmake -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_BUILD_TYPE=Release ..., then in the build directory: cpack -G RPM
set(CPACK_GENERATOR "RPM")
set(CPACK_PACKAGE_NAME "pinshuo-mini-fcitx5")
# Release builds override the package version with -DPINSHUO_RELEASE_VERSION=x.y.z (taken from the release tag); if it is not set, the placeholder version in project() above is used.
set(PINSHUO_RELEASE_VERSION "" CACHE STRING "Version of the RPM package; empty means the project version")
if(PINSHUO_RELEASE_VERSION)
    set(CPACK_PACKAGE_VERSION "${PINSHUO_RELEASE_VERSION}")
else()
    set(CPACK_PACKAGE_VERSION "${PROJECT_VERSION}")
endif()
set(CPACK_PACKAGING_INSTALL_PREFIX "${CMAKE_INSTALL_PREFIX}")
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "Pinshuo mini pinyin input method for fcitx5")
set(CPACK_PACKAGE_DESCRIPTION "Pinshuo mini pinyin input method for fcitx5. Talks to the Pinshuo mini Gateway; candidates are shown in fcitx5's own candidate window.")
set(CPACK_RPM_PACKAGE_RELEASE "1")
set(CPACK_RPM_PACKAGE_LICENSE "Apache-2.0")
set(CPACK_RPM_FILE_NAME "RPM-DEFAULT")
# The package does not own directories that belong to other packages (/usr/lib64, fcitx5's own plugin and config directories, icon themes): otherwise uninstalling would try to delete them, and they could conflict with those packages.
set(CPACK_RPM_EXCLUDE_FROM_AUTO_FILELIST_ADDITION
    "${CMAKE_INSTALL_FULL_LIBDIR}" "${CMAKE_INSTALL_FULL_LIBEXECDIR}" "${CMAKE_INSTALL_FULL_DATADIR}"
    "${CMAKE_INSTALL_FULL_LIBDIR}/fcitx5" "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5"
    "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5/addon" "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5/inputmethod"
    "${CMAKE_INSTALL_FULL_DATADIR}/icons" "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor"
    "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor/scalable" "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor/scalable/apps")
include(CPack)

if(PINSHUO_BUILD_TESTS)
    # Shell integration tests: in-process fcitx5 + a recording fake input box + a fake Gateway process (a Rust executable).
    set(PINSHUO_HARNESSES load-harness pinyin-harness)
    # shell-harness compiles the shell's own source (src/shell.cpp) into the test program and calls its callbacks directly.
    if(PINSHUO_TEST_HOOKS)
        list(APPEND PINSHUO_HARNESSES shell-harness)
    endif()
    foreach(harness ${PINSHUO_HARNESSES})
        add_executable(${harness} tests/${harness}.cpp)
        # load-harness and pinyin-harness do not link the core library: they only load the plugin through fcitx5, so the core library in the installed package is the one in the process.
        # (shell-harness calls the shell's callbacks directly, so it links the core.)
        target_link_libraries(${harness} PRIVATE PkgConfig::FCITX5CORE)
        add_dependencies(${harness} pinshuo_rust)
        target_include_directories(${harness} PRIVATE tests)
        target_compile_definitions(${harness} PRIVATE PINSHUO_FAKE_GATEWAY="${PINSHUO_FAKE_GATEWAY}")
    endforeach()
    if(PINSHUO_TEST_HOOKS)
        target_link_libraries(shell-harness PRIVATE pinshuo_mini_fcitx5_core)
        target_sources(shell-harness PRIVATE src/shell.cpp)
        target_include_directories(shell-harness PRIVATE src)
    endif()
endif()
