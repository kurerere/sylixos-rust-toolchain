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

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，运行期禁止 `dlclose`。
- **`AF_UNIX` 行为差异**：`SO_RCVTIMEO`/`SO_SNDTIMEO`、`MSG_PEEK` 与 vectored I/O 语义与 Linux 不一致，应避免依赖。
- **`VPROC_EXIT_FORCE=0` 与 `SIGTERM`**：`VPROC_EXIT_FORCE` 为 TShell 变量而非进程环境变量；默认 `0` 下，`main` 返回或未接管 `SIGTERM` 均不强制终止后台工作线程，主线程会阻塞等待，服务须显式处理 `SIGTERM` 并在退出前关闭运行时与工作线程。
- **无 `fork()` 与 `pre_exec`**：`fork()` 返回 `ENOSYS`；`Command` 基于 `posix_spawn`，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`。

## 许可证

本仓库自有脚本与配置采用 MIT / Apache-2.0 双协议（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）；`crates/` 与 `patches/` 遵循各自上游开源协议。
