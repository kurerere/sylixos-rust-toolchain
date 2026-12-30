# SylixOS Rust 工具链

面向 SylixOS 用户态的独立 Rust 交叉编译工具链，支持 `aarch64-unknown-sylixos`（兼容只读 `ecs365` / `ecs390` 双基线，已完成双板真机验证）与 `x86_64-unknown-sylixos`（基于 SylixOS 3.6.5 LTS `X86_64/Release` 完成离线交叉工具链、四维 ABI 与 ELF 校验；无 x86_64 真机板卡，未做板端实测）。

平台四层职责边界、双基线 ABI 契约、原语微基准与 SylixOS Base 改进项见 [docs/PLATFORM_CONTRACT.md](docs/PLATFORM_CONTRACT.md)。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`。构建已启用 `static-libstdcpp = true` 彻底消除 `GLIBCXX_3.4.32` 依赖；当前 Debian 13 构建产物因静态链入 `libstdc++.a` 引入 `__isoc23_strtoul@GLIBC_2.38` 与 `arc4random@GLIBC_2.36`，硬性运行门槛为 **`GLIBC_2.38`**（其余工具与宿主 `libstd` 为 `GLIBC_2.34`）。如需支持 Ubuntu 22.04（glibc 2.35）或 Debian 12（glibc 2.36），须在对应低版本 glibc 容器中构建。
- 官方交叉编译器：`aarch64-sylixos-elf-*`（构建 `x86_64-unknown-sylixos` 时另需 `x86_64-sylixos-elf-*`）
- 只读 SylixOS Base 目录（Release 版 `libsylixos` 与 `libcextern`；`x86_64` 使用含 `build/X86_64/Release` 的目录）
- `python3`

## 安装与使用

发布包 `sylixos-rust-toolchain-<rust_tag>-linux-x86_64.tar.gz`（当前 `1.100.1` 经 `libLLVM` 软链去重与全量 strip 后由 `300.0 MiB` 缩至 **`222.27 MiB`**，解压 `995.9 MiB` → `715.87 MiB`）采用可复现 tar 元数据与构建路径脱敏，内置 `MANIFEST.json` 与 `share/sylixos/patch-crates-io.toml`：

```bash
sha256sum -c sylixos-rust-toolchain-1.100.1-linux-x86_64.tar.gz.sha256
tar -xzf sylixos-rust-toolchain-1.100.1-linux-x86_64.tar.gz -C /opt
rustup toolchain link sylixos /opt/sylixos-rust-toolchain
```

不使用 `rustup` 时，将 `/opt/sylixos-rust-toolchain/bin` 加入 `PATH`。

纯 `std` 项目可直接构建：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo +sylixos build --target aarch64-unknown-sylixos --release

export SYLIXOS_X86_64_BASE=/path/to/sylixos-x86_64-base
cargo +sylixos build --target x86_64-unknown-sylixos --release
```

工具链默认 panic 策略已启用 **`panic=unwind`**（`aarch64-unknown-sylixos` 与 `x86_64-unknown-sylixos` 均复用 GCC `crtbegin.o` `DT_INIT` `__register_frame_info` 与 `libgcc.a`，保持 `eh_frame_header: false` 与 `TlsModel::Emulated`）。`#![no_std]` + `panic = "abort"` 工程须配合 `RUSTC_BOOTSTRAP=1` 与 `-Z build-std=core,alloc` 构建，避免从预编 `panic=unwind` 的 `libcore` 带出未定义的 `rust_eh_personality`。

包含 `libc` 在内的全部 25 个补丁 crate 均位于 `crates/`，统一登记在 `crates/patch-crates-io.toml` 与 `crates/UPSTREAM.toml`（锁定上游版本与 SHA-256），最小补丁归档于 `patches/crates/`。外部项目可使用 `tools/crates-sync.py gen-config` 一键生成 `.cargo/config.toml` 的 `[patch.crates-io]` 配置，或直接按单一 Git 仓库 URL / 本地路径引用（交叉 GCC 不在默认位置时分别设置 `SYLIXOS_CC` 或 `SYLIXOS_X86_64_CC`）：

```bash
PYTHONDONTWRITEBYTECODE=1 python3 tools/crates-sync.py gen-config --mode git --tag v1.100.1-sylixos.1
```

```toml
[patch.crates-io]
libc = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
mio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
tokio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
```

### 补丁 Crate 清单与要点

- **基础与运行时**：`libc`（0.2.192，按架构区分 `wchar_t`：`aarch64` 为 `c_uint`，`x86_64` 为 `c_int`；收口 `WIFEXITED`/`WIFSIGNALED`/`WIFCONTINUED` 互斥宏与 `kill`/`sigqueue`/`fgets`/`ttyname_r` 64 位包装）、`cc`（1.16.0，支持 `aarch64-unknown-sylixos` 与 `x86_64-unknown-sylixos`，ARM64 统一传入 `-mno-outline-atomics`，对 SylixOS 基线头文件含 `libcextern/libcextern/include` 使用 `-isystem`，并支持 `SYLIXOS_CC` / `SYLIXOS_X86_64_CC` 与 `SYLIXOS_BASE` / `SYLIXOS_X86_64_BASE` 环境变量定位编译器与头文件）、`errno`（0.3.15）、`getrandom-0.2`（0.2.15）/ `getrandom-0.3`（0.3.3）/ `getrandom-0.4`（0.4.4）、`parking_lot_core`（0.9.12）、`num_cpus`（1.17.0）、`memmap2`（0.9.12）、`walkdir`（3.1.1）。上游未修改的 `terminal_size` 0.4.4 已直接复用本仓 `crates/rustix` 在双架构零报错编译，无需补丁。
- **网络、异步与加密**：`socket2`（0.6.7）、`mio`（1.2.6）、`tokio`（1.55.1）、`ring`（0.17.14）、`if-addrs`（0.16.0）。
- **系统接口（双基线非 `*at` 策略）**：`rustix`（1.1.7，`use-libc` 后端）、`nix-0.30`（0.30.1）/ `nix-0.31`（0.31.4）/ `nix-0.32`（0.32.0）、`faccess`（0.2.4）。严格遵循 `ecs365` / `ecs390` 双基线导出交集，裁剪仅 `ecs390` 存在的 `*at`/`AT_*` 族接口以保证产物跨版本可加载；对齐 BSD `sockaddr*` 长度字段（含 `SockaddrLike::len()`）、无 `d_ino` 的 `dirent` 及 `termios` 布局。
- **TLS、随机源、网卡与命令行批处理**：
  - `aws-lc-sys`（0.48.0）：`sylixos` 下跳过 `-pthread` 与 `find_package(Threads)`、启用 `-DOPENSSL_SYLIXOS=1` 与 ARM64 `-mno-outline-atomics`、`cmake_builder` 显式传入 `CMAKE_SYSTEM_PROCESSOR=target_arch()`（恢复 AArch64 汇编产物）、关闭 ELF 弱符号钩子、以固定 `x0` 的 EL0 寄存器探测 `id_aa64pfr0_el1`/`id_aa64isar0_el1`、使用 `getentropy` + `jitterentropy` 熵源并标记无 `fork`；内置对齐 `aarch64-unknown-sylixos` ABI（`tm`/`pthread_rwlock_t`/`FILE`）的预生成绑定，免 `bindgen`/`libclang` 支持 `aws-lc-rs 1.20`、`rustls 0.23` 与 `reqwest 0.13` 默认 TLS 后端（`x86_64_unknown_sylixos` 暂缺预生成绑定）。
  - `openssl-probe`（0.2.2）：新增 SylixOS 默认系统 CA 路径 `/lib/jsre/certs/ca-certificates.crt` 与 `/lib/jsre/certs`（兼容 `/etc/ssl/certs`），使 `rustls-native-certs` 在无 `SSL_CERT_FILE`/`SSL_CERT_DIR` 环境变量时也能自动发现根证书。
  - `rand-0.8`（0.8.8）：`ReseedingRng` 在 `target_os = "sylixos"` 上跳过 `pthread_atfork`，避免 `thread_rng()` 与 HTTP Digest 认证触发 `ENOSYS` panic。
  - `network-interface`（1.1.4）：为 `target_os = "sylixos"` 添加 `libc` 依赖与独立 `src/target/sylixos.rs` 实现（基于 `getifaddrs` 与 `AF_LINK` 枚举网卡及 IPv4/IPv6 地址），并补齐 `check-cfg` 声明。
  - `argmax`（0.4.0）：绕开误报的 `sysconf(_SC_ARG_MAX)=64` 与 ARM64 64 KiB 页扣减归零问题，采用 64 KiB 净字节预算并限制单批 `argv` 总参数个数 `<= 120`，防止触碰内核 `posix_spawn` 128 参数上限而静默截断。

### 真实 CLI 应用交叉构建参考

将上游源码引入 `[patch.crates-io]`（上游自带 `Cargo.lock` 锁旧版本时先移除或刷新以命中 patch），使用以下构建参数即可生成双基线兼容的 ARM64 Release ELF：

- **`fd`（`fd-find 10.5.2`）**：关闭默认 `use-jemalloc`，开启 `completions`：

```bash
cargo +sylixos build --release --target aarch64-unknown-sylixos --no-default-features --features completions
```

  板端使用 `-x`/`-X` 时，目标子命令须传真实 ELF（如 `/usr/local/bin/wc`、`/usr/local/bin/sha256sum`），不可调用 ttinyShell 内建命令；超 120 个文件时 `-X` 经 `crates/argmax` 自动分批执行。

- **`xh`（`0.25.3`）**：基于 `reqwest 0.12` 与 `ring 0.17.14`（新版 `reqwest 0.13` / `rustls` 默认 `aws-lc-rs` 后端已由 `crates/aws-lc-sys` 支持）：

```bash
cargo +sylixos build --release --target aarch64-unknown-sylixos --no-default-features --features rustls,network-interface
```

  支持 HTTP/1.1、HTTPS TLS 1.3 + HTTP/2（ALPN `h2`）、自动发现系统 CA 或通过 `SSL_CERT_FILE`/`--verify` 指定根证书、Basic/Digest 认证及 `--interface <ifname>` 网卡绑定。

## 源码复现与校验入口

上游 `rust` 与 `rust/library/backtrace` 基准 commit 及补丁位于 `patches/`，25 个补丁 crate 基线与补丁位于 `crates/UPSTREAM.toml` 与 `patches/crates/`（参数详见各脚本 `--help`）：

```bash
bash tools/setup-source.sh --fetch
bash tools/export-patches.sh
SYLIXOS_BASE=/path/to/sylixos-base bash tools/build-toolchain.sh --tarball
SYLIXOS_BASE=/path/to/sylixos-base SYLIXOS_X86_64_BASE=/path/to/sylixos-x86_64-base bash tools/build-toolchain.sh --tarball
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py <elf>
python3 tools/check-elf.py --arch x86_64 --base /path/to/sylixos-x86_64-base <elf>
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py
python3 tools/abi-probe/run.py --arch x86_64 --base /path/to/sylixos-x86_64-base
PYTHONDONTWRITEBYTECODE=1 python3 tools/crates-sync.py check --offline --require-patches
PYTHONDONTWRITEBYTECODE=1 python3 tools/self-test.py
python3 tools/run-regression.py --suite all --base365 <lts365-base> --base390 <ecs390-base> --board <board-ip> --exec-test --log-dir <dir>
PYTHONDONTWRITEBYTECODE=1 python3 tools/check-repo.py --require-dist
```

- **多架构构建、原生链接器与产物清单（`tools/build-toolchain.sh`）**：默认输出 `dist/sylixos-rust-toolchain` 与可复现 tarball `dist/sylixos-rust-toolchain-<rust_tag>-linux-x86_64.tar.gz`（含 `.sha256`、`MANIFEST.json` 与 `share/sylixos/patch-crates-io.toml`）。静态 ABI 标志已下沉至目标规格 `pre_link_args`；链接包装器由纯 `std` 原生 Rust 二进制 `tools/sylixos-rust-ld` 构建，并以相对软链 `bin/aarch64-sylixos-rust-ld`、`bin/x86_64-sylixos-rust-ld` 分派架构（自动剥离 `-rpath`/`-pie`/`-z relro`/`-z now`/具名版本脚本并区分 app 与 cdylib）。默认开启 `libLLVM` 软链去重、宿主机 ELF strip 与 `--remap-path-prefix` 路径脱敏；`--pack-only` 校对 stage1 指纹防复用陈旧构建。
- **离线 `rust-src` 打包（`tools/build-toolchain.sh`）**：默认将 `rust/library`、同步复制并重写相对路径后的 `crates/libc`（不改动源仓库）以及离线 `vendor/` 与 `.cargo/config.toml` 一并打包至 `<sysroot>/lib/rustlib/src/rust/library`，支持 `rust-analyzer` 源码跳转与 `-Z build-std` 离线解析。常用开关：`--no-rust-src`、`--no-rust-src-vendor`、`--rust-src-only`（配 `--tarball` 重打压缩包）。
- **生态补丁同步与治理（`tools/crates-sync.py`）**：基于 `crates/UPSTREAM.toml` 锁定版本与 SHA-256，提供 `export-patches`（导出至 `patches/crates/*.patch`）、`check`（支持 `--offline` 与 `--require-patches` 校验双向清单、多版本模板组与零漂移）、`rebase <dir> <new-ver>`（3-way 合并辅助）、`materialize` 与 `gen-config`。
- **ELF 产物校验（`tools/check-elf.py`）**：按 `symbol.c`、`libcextern.so`、`libvpmpdm.so` 拆分符号提供方（`cdylib` 排除仅由 `libvpmpdm.so` 提供的符号）；实施 `DT_NEEDED` 白名单，支持 `--sysroot` 与 `--extra-lib` 解析动态链接 `libstd-*.so`（`-C prefer-dynamic`）；拦截 `PT_TLS`、`PT_GNU_RELRO`、`PT_GNU_EH_FRAME`、`PT_INTERP`、可执行 `PT_GNU_STACK`、`DT_RPATH`/`DT_RUNPATH`、ARM64 内联/外联 LSE（可用 `--allow-lse` 放行），提供 `--strict-release` 拦截宿主路径字符串。
- **离线 ABI 全量校验（`tools/abi-probe/run.py`）**：基于 `rustdoc JSON` 对 `crates/libc` 做四维离线校验（常量值与符号风险、类型与字段布局、含 `typedef` 追踪的函数/静态签名、动态库 `FUNC`/`OBJ` 符号表与提供方），支持 `--arch {aarch64,x86_64}`、`--base365`/`--base390` 与 `--sym-base*`。
- **工具链校验器自测（`tools/self-test.py`）**：构造正/负向夹具验证 `check-repo.py`、`check-elf.py` 与 `abi-probe` 全部拦截路径，接入 `.github/workflows/ci.yml` 无板 CI。
- **仓内回归套件与原语微基准（`tools/run-regression.py`）**：自动发现 `tests/` 下的套件（含 `m0-smoke`、`m3-demo`、`realworld-app`、`regression-suite`、`std-suite` 与原语微基准 `microbench`）并默认使用外部临时 `target-dir`，完成交叉编译、双基线 `tools/check-elf.py` 与可选 `--board` 上板执行；支持 `--log-dir` 归档每套件原始输出与 `manifest.json`，测后执行 `/tmp` 全量与 `ps` 进程表前后 diff 零残留核查。
- **板端测试执行器（`tools/sylixos-test-runner.py`）**：作为 `cargo test` runner 上传并在 SylixOS 开发板上运行交叉编译产物。`auto` 模式自动识别 `panic=unwind` 产物并默认走 `native` 模式原生执行 `#[should_panic]`，无需 `-Zpanic_abort_tests`；对显式 `-C panic=abort` 产物保持 `hybrid` / `abort_only` / `skip` 向下兼容（在 `panic=unwind` 目标上显式加 `-Zpanic_abort_tests` 时请同时设 `SYLIXOS_TEST_MODE=hybrid`）：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
export SYLIXOS_BOARD=<board-ip>
export SYLIXOS_SYDB=/path/to/sydb.py
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUNNER="python3 $(pwd)/tools/sylixos-test-runner.py"
cargo +sylixos test --target aarch64-unknown-sylixos -- --test-threads=1
```

上游标准库、核心生态测试套与原语微基准的双板实测结果见 [tests/UPSTREAM_TEST_RESULTS.md](tests/UPSTREAM_TEST_RESULTS.md)。

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，运行期禁止 `dlclose`。
- **`AF_UNIX` 行为差异**：`AF_UNIX SOCK_STREAM` 的 `connect()` 同步阻塞等待对端 `accept()` 握手；`MSG_PEEK`、`shutdown(SHUT_WR)` 半关闭读缓冲、`SO_PEERCRED`、非阻塞 `SOCK_DGRAM` 写满返回值及 `readv`（`std` 已回退 `default_read_vectored`）与 Linux 存在内核差异。
- **lwIP 与 `poll` 边界**：不支持 `SO_REUSEPORT`；`SO_SNDBUF` 不可动态缩小；connected UDP 不上报 ICMP Port Unreachable；无 `POLLRDHUP`/`EPOLLRDHUP`（TCP/UDS 对端半关闭不会触发 `is_read_closed()`）。
- **`VPROC_EXIT_FORCE=0` 与进程退出**：`VPROC_EXIT_FORCE` 为 TShell 变量而非进程环境变量；默认 `0` 下，`main` 返回或未接管 `SIGTERM` 均不强制终止后台工作线程，主线程会阻塞等待，服务须显式处理 `SIGTERM` 并在退出前关闭运行时与工作线程。多线程 Rust 进程中主线程调用 `std::process::exit(1)` 会因 `LW_VPROC_EXIT_FORCE` 清理子线程产生 `0x0901`（与外部 `kill -9` 无法区分），非主线程调用 `exit(1)` 则产生 `0x0f01`（与外部 `kill -TERM` 无法区分）；`exit(N != 1)` 均已在 `std` 正确还原退出码。
- **`eventfd`、`pipe2` 与 `tcgetattr` 内核返回差异**：SylixOS `eventfd` 在 `O_NONBLOCK` 且计数器为 0 时调用 `_ErrorHandle(EAGAIN)` 但返回 `0` 而非 `-1`；`pipe2` 非阻塞空读在 3.9.1 LTS 返 `-1/EAGAIN`，在 3.9.0 ECS 返 `0`；3.9.1 LTS 上对非 tty（如 `stdin` 或 `/dev/null`）调用 `tcgetattr` 返回 `ENOSYS` 而非 `ENOTTY`。
- **`panic=unwind` 与并发 `abort()` 边界**：默认目标策略已切为 `panic=unwind`；若显式切回 `panic=abort`，板端多线程并发触发 `abort()` 仍可能产生不可杀内核安全区阻塞线程，跑高并发测试建议传 `--test-threads=1`（`sylixos-test-runner.py` 在失败二分阶段默认自动追加）。
- **无 `fork()`、`pre_exec`、`mkfifo` 与 `pthread_atfork`**：`fork()`、`pthread_atfork()`、`mkfifo()` 均返回 `ENOSYS`；`Command` 基于 `posix_spawn`，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`，`Command::exec` 退出前会先设置 `LW_VPROC_EXIT_FORCE`；依赖 `pthread_atfork` 的 `rand 0.8` 已在 `crates/rand-0.8` 提供规避补丁。
- **`sysconf(_SC_ARG_MAX)` 与 `posix_spawn` 参数上限**：SylixOS `sysconf(_SC_ARG_MAX)` 返回 `64`（`LW_CFG_SHELL_MAX_KEYWORDLEN`），且 `posix_spawn` 参数解析受 `LW_CFG_SHELL_MAX_PARAMNUM=128` 截断限制；`std::process::Command::spawn` 已前置检查 `argv`/`envp` 数量（`> 128` 返回 `E2BIG`），批量拼装外部命令参数时应使用 `crates/argmax` 补丁或将单批 `argv` 个数控制在 120 以内。
- **`x86_64-unknown-sylixos` 当前边界**：`aws-lc-sys 0.48.0` 暂缺 `x86_64_unknown_sylixos` 预生成绑定（需独立 `bindgen` 工程生成，不阻塞其余核心 crate 与 `ring 0.17.14`）；目前无 x86_64 真机板卡，仅完成离线工具链、四维 ABI 与 ELF 校验。

## 许可证

本仓库自有脚本与配置采用 MIT / Apache-2.0 双协议（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）；`crates/` 与 `patches/` 遵循各自上游开源协议。
