# SylixOS ARM64 Rust 工具链

面向 SylixOS ARM64 (`aarch64-unknown-sylixos`) 用户态的独立 Rust 交叉编译工具链，零改动兼容只读 SylixOS Base（已验证 `ecs365` 与 `ecs390`）。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`
- 官方交叉编译器：`aarch64-sylixos-elf-*`
- 只读 SylixOS Base 目录（Release 版 `libsylixos` 与 `libcextern`）
- `python3`

## 安装与使用

```bash
sha256sum -c sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz.sha256
tar -xzf sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz -C /opt
rustup toolchain link sylixos /opt/sylixos-rust-toolchain-aarch64
```

不使用 `rustup` 时，将 `/opt/sylixos-rust-toolchain-aarch64/bin` 加入 `PATH`。

纯 `std` 项目可直接构建：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo +sylixos build --target aarch64-unknown-sylixos --release
```

包含 `libc` 在内的全部补丁 crate 均位于 `crates/`。外部项目可通过本地路径（见 `crates/patch-crates-io.toml`）或单一 Git 仓库 URL 直接在 `[patch.crates-io]` 引用（`aarch64-sylixos-elf-gcc` 不在默认位置时设置 `SYLIXOS_CC`）：

```toml
[patch.crates-io]
libc = { git = "https://github.com/kurerere/sylixos-rust-toolchain", tag = "v1.100.1-sylixos.1" }
mio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", tag = "v1.100.1-sylixos.1" }
tokio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", tag = "v1.100.1-sylixos.1" }
```

## 源码复现与校验入口

上游 `rust` 与 `rust/library/backtrace` 基准 commit 及补丁位于 `patches/`（参数详见各脚本 `--help`）：

```bash
bash tools/setup-source.sh --fetch
bash tools/export-patches.sh
SYLIXOS_BASE=/path/to/sylixos-base bash tools/build-toolchain.sh
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py <elf>
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py
python3 tools/check-repo.py
```

- **离线 ABI 全量校验（`tools/abi-probe/run.py`）**：基于 `rustdoc JSON` 对 `crates/libc` 做四维离线校验（常量值、类型与字段布局、函数/静态签名、动态库符号表）。默认要求 `--base`（或 `SYLIXOS_BASE`）同时包含源码头文件与 Release 动态库；若头文件与动态库分属不同目录，可通过 `--sym-base` 指定动态库目录（双基线可用 `--base365`/`--base390` 及 `--sym-base365`/`--sym-base390`）。
- **板端测试执行器（`tools/sylixos-test-runner.py`）**：作为 `cargo test` runner 上传并在 SylixOS 开发板上运行交叉编译产物，内置失败二分定位与 `#[should_panic]` 校验。推荐配合 `-Zpanic_abort_tests` 以精确校验 `#[should_panic]` 预期消息（不加该标志时默认跳过 `#[should_panic]`，或设 `SYLIXOS_TEST_SHOULD_PANIC=abort_only` 仅校验 `SIGABRT`）：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
export SYLIXOS_BOARD=<board-ip>
export SYLIXOS_SYDB=/path/to/sydb.py
export RUSTC_BOOTSTRAP=1
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUSTFLAGS="-Zpanic_abort_tests"
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUNNER="python3 $(pwd)/tools/sylixos-test-runner.py"
cargo +sylixos test --target aarch64-unknown-sylixos -- --test-threads=1
```

上游标准库与核心生态测试套的双板实测结果及差异清单见 [tests/UPSTREAM_TEST_RESULTS.md](tests/UPSTREAM_TEST_RESULTS.md)。

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，运行期禁止 `dlclose`。
- **`AF_UNIX` 行为差异**：`AF_UNIX SOCK_STREAM` 的 `connect()` 同步阻塞等待对端 `accept()` 握手；`MSG_PEEK`、`shutdown(SHUT_WR)` 半关闭读缓冲、`SO_PEERCRED`、非阻塞 `SOCK_DGRAM` 写满返回值及 `readv`（`std` 已回退 `default_read_vectored`）与 Linux 存在内核差异。
- **lwIP 与 `poll` 边界**：不支持 `SO_REUSEPORT`；`SO_SNDBUF` 不可动态缩小；connected UDP 不上报 ICMP Port Unreachable；无 `POLLRDHUP`/`EPOLLRDHUP`（TCP/UDS 对端半关闭不会触发 `is_read_closed()`）。
- **`VPROC_EXIT_FORCE=0` 与进程退出**：`VPROC_EXIT_FORCE` 为 TShell 变量而非进程环境变量；默认 `0` 下，`main` 返回或未接管 `SIGTERM` 均不强制终止后台工作线程，主线程会阻塞等待，服务须显式处理 `SIGTERM` 并在退出前关闭运行时与工作线程。非主线程调用 `exit(1)` 时内核状态字为 `0x0f01`，与外部真实 `kill -TERM` 无法区分（`exit(N != 1)` 均已在 `std` 正确还原退出码）。
- **多线程并发 `abort()` 与测试并发度**：目标采用 `panic=abort`，板端多线程并发触发 `abort()` 或超时强杀高并发进程时可能出现不可杀内核安全区阻塞线程；跑包含 `catch_unwind` 或高并发压测的测试二进制建议传 `--test-threads=1`（`sylixos-test-runner.py` 在失败二分阶段默认自动追加）。
- **无 `fork()`、`pre_exec`、`mkfifo` 与 `pthread_atfork`**：`fork()`、`pthread_atfork()`、`mkfifo()` 均返回 `ENOSYS`；`Command` 基于 `posix_spawn`，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`；依赖 `pthread_atfork` 的第三方 crate（如 `rand 0.8`）需在目标侧规避或升级。

## 许可证

本仓库自有脚本与配置采用 MIT / Apache-2.0 双协议（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）；`crates/` 与 `patches/` 遵循各自上游开源协议。
