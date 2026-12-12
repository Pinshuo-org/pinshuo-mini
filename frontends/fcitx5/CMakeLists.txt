# 拼说mini 的 fcitx5 前端:Rust cdylib(core/,pinshuo-fcitx5-core)加最薄的 C++ 壳(src/,一个插件库)。
# 不依赖 gRPC、protobuf:它们在 Rust 一侧(静态链进 cdylib)。
# 在容器里构建和测试:tests/run-in-container.sh(见 README.md)。
cmake_minimum_required(VERSION 3.18)
project(pinshuo_mini_fcitx5 VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
# 壳的符号不导出(只有 FCITX_ADDON_FACTORY 的入口例外)。
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)

# CMAKE_INSTALL_LIBDIR 和 CMAKE_INSTALL_DATADIR 来自这里。没有它们,下面的安装目录会变成绝对路径(/fcitx5/...),装进文件系统根。
include(GNUInstallDirs)

option(PINSHUO_BUILD_TESTS "Build the test harnesses (and the fake Gateway they use)" ON)
# shell-harness 要调核心多导出的一个函数(test-hooks 特性)。安装包不带它。
option(PINSHUO_TEST_HOOKS "Build the core with the test-hooks feature (needed by shell-harness)" ${PINSHUO_BUILD_TESTS})

find_package(PkgConfig REQUIRED)
# 壳用到 CommonCandidateList::setCursorIndex 和 EventDispatcher::scheduleWithContext,最早在 fcitx5 5.1.9 里有;更老的版本编不过。
pkg_check_modules(FCITX5CORE REQUIRED IMPORTED_TARGET Fcitx5Core>=5.1.9)
find_program(CARGO cargo REQUIRED)

# ---- Rust 核心:libpinshuo_mini_fcitx5_core.so(以及测试用的假 Gateway)----
# cargo 在工作区里跑(../..):核心建在 frontends/core 和协议 crate 上。目标目录在构建树里。
# --locked:Cargo.lock 决定版本(可重复;构建从不改它)。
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

# ---- C++ 壳:一个插件库,没有逻辑(src/)----
add_library(pinshuo_mini SHARED src/pinyin.cpp src/shell.cpp)
target_link_libraries(pinshuo_mini PRIVATE pinshuo_mini_fcitx5_core PkgConfig::FCITX5CORE)
set_target_properties(pinshuo_mini PROPERTIES OUTPUT_NAME pinshuo-mini INSTALL_RPATH "$ORIGIN")

# 插件的 conf。构建树里的那份用绝对路径指向库(测试从那里加载);装好的那份用 fcitx5 在自己的库目录里找库的写法。
# pinshuo-mini.conf 里的 Category=InputMethod 让 fcitx5 把插件当输入法:它会在插件上调 listInputMethods(),所以插件类要继承
# InputMethodEngine(V2)(见 src/pinyin.cpp)。inputmethod/pinshuo-mini.conf 是输入法条目本身;没有它,插件只被当成插件列出。
set(PINSHUO_ADDON_LIBRARY "${CMAKE_CURRENT_BINARY_DIR}/libpinshuo-mini")
configure_file(src/pinshuo-mini.conf.in "${CMAKE_CURRENT_BINARY_DIR}/pinshuo-mini.conf" @ONLY)
set(PINSHUO_ADDON_LIBRARY "libpinshuo-mini")
configure_file(src/pinshuo-mini.conf.in "${CMAKE_CURRENT_BINARY_DIR}/install/pinshuo-mini.conf" @ONLY)
configure_file(src/pinshuo-mini-im.conf "${CMAKE_CURRENT_BINARY_DIR}/inputmethod/pinshuo-mini.conf" COPYONLY)
configure_file(src/pinshuo-mini-im.conf "${CMAKE_CURRENT_BINARY_DIR}/install/inputmethod/pinshuo-mini.conf" COPYONLY)

# 核心库装在 fcitx5 的库目录里,插件库的 RPATH 是 $ORIGIN,所以它们找得到彼此。
install(PROGRAMS "${PINSHUO_CORE_LIBRARY}" DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
install(TARGETS pinshuo_mini LIBRARY DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/install/pinshuo-mini.conf" DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/addon")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/install/inputmethod/pinshuo-mini.conf" DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/inputmethod")
install(FILES icons/pinshuo-mini.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps")

# ---- RPM:一个包 pinshuo-mini-fcitx5(核心库、插件库、两个 conf、图标)----
# 共享库依赖(fcitx5 的库、libc 等;gRPC 静态链进 Rust 核心)由 rpmbuild 按 ELF 自动算出,这里不手写。
# 构建:cmake -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_BUILD_TYPE=Release ...,然后在构建目录里:cpack -G RPM
set(CPACK_GENERATOR "RPM")
set(CPACK_PACKAGE_NAME "pinshuo-mini-fcitx5")
# 发行构建用 -DPINSHUO_RELEASE_VERSION=x.y.z 覆盖包版本(取自发布标签);不设则用上面 project() 里的占位版本。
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
# 包不拥有别的包的目录(/usr/lib64、fcitx5 自己的插件和配置目录、图标主题):否则卸载时会试图删它们,也可能和那些包冲突。
set(CPACK_RPM_EXCLUDE_FROM_AUTO_FILELIST_ADDITION
    "${CMAKE_INSTALL_FULL_LIBDIR}" "${CMAKE_INSTALL_FULL_LIBEXECDIR}" "${CMAKE_INSTALL_FULL_DATADIR}"
    "${CMAKE_INSTALL_FULL_LIBDIR}/fcitx5" "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5"
    "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5/addon" "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5/inputmethod"
    "${CMAKE_INSTALL_FULL_DATADIR}/icons" "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor"
    "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor/scalable" "${CMAKE_INSTALL_FULL_DATADIR}/icons/hicolor/scalable/apps")
include(CPack)

if(PINSHUO_BUILD_TESTS)
    # 壳的集成测试:进程内的 fcitx5 + 一个会记录的假输入框 + 假 Gateway 进程(Rust 可执行文件)。
    set(PINSHUO_HARNESSES load-harness pinyin-harness)
    # shell-harness 把壳自己的源码(src/shell.cpp)编进测试程序,直接调它的回调。
    if(PINSHUO_TEST_HOOKS)
        list(APPEND PINSHUO_HARNESSES shell-harness)
    endif()
    foreach(harness ${PINSHUO_HARNESSES})
        add_executable(${harness} tests/${harness}.cpp)
        # load-harness 和 pinyin-harness 不链接核心库:它们只经 fcitx5 加载插件,这样装好的包里的核心库才是进程里那一份。
        # (shell-harness 直接调壳的回调,要链接核心。)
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
