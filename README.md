# SylixOS ARM64 Rust 工具链

面向 SylixOS ARM64 (`aarch64-unknown-sylixos`) 用户态的独立 Rust 交叉编译工具链，基于 Rust `1.100.1`（LLVM `23.1.5`）与 `libc 0.2.192`。

工具链直接对接官方 `aarch64-sylixos-elf-gcc` 与只读 SylixOS Base，无需改动 Base 源码或二进制，编译产物默认对齐 `ecs365` 与 `ecs390` 公共动态符号基线。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`
- 官方 SylixOS ARM64 交叉编译器：`aarch64-sylixos-elf-gcc`、`aarch64-sylixos-elf-readelf`、`aarch64-sylixos-elf-objdump`
- SylixOS Base 目录（只读）：需包含 Release 版 `libsylixos`（含 `libvpmpdm.so`、`symbol.c`）与 `libcextern`（含 `libcextern.so`），支持 `libsylixos/Release` 及 `libsylixos/build/ARM64_*/Release` 目录布局
- `python3`：供内置链接封装器 `aarch64-sylixos-rust-ld` 及校验脚本运行

## 快速安装

校验并解压发布包：

```bash
sha256sum -c rust-sylixos-aarch64-x86_64-linux.tar.gz.sha256
tar -xzf rust-sylixos-aarch64-x86_64-linux.tar.gz -C /opt
```

方式一：接入 `rustup`（推荐）：

```bash
rustup toolchain link sylixos /opt/aarch64-unknown-sylixos-toolchain
```

方式二：不依赖 `rustup`，直接加入 `PATH`：

```bash
export PATH="/opt/aarch64-unknown-sylixos-toolchain/bin:$PATH"
```

## 使用方法

### 纯 `std` 项目

纯 `std` 项目无需任何 `[patch.crates-io]` 配置。设置 `SYLIXOS_BASE`（若 `aarch64-sylixos-elf-gcc` 不在 `PATH` 或默认安装目录，同时设置 `SYLIXOS_CC`）后即可直接编译：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo +sylixos build --target aarch64-unknown-sylixos --release
```

若通过 `PATH` 直接使用解压后的工具链：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo build --target aarch64-unknown-sylixos --release
```

`rustc` 在编译 `aarch64-unknown-sylixos` 时会自动调用同目录下的 `aarch64-sylixos-rust-ld`，完成 `-fPIC`、`-ffixed-x18`、`-mstrict-align`、`-fno-short-enums`、`-fsigned-char`、64KB 页对齐、SysV hash 及动态库链接参数装配。

### 第三方生态 Crate

对于尚未合入上游 `target_os = "sylixos"` 支持的第三方 crate，可在业务工程 `Cargo.toml` 中通过 `[patch.crates-io]` 指向本仓库的 `libc/` 与 `crates/` 目录。当前已提供适配补丁的 crate 包括 `libc`、`cc`、`getrandom`（0.2 / 0.3 / 0.4）、`socket2`、`mio`、`tokio`、`parking_lot_core`、`num_cpus`（完整清单与模板见 `crates/README.md`、`crates/patch-crates-io.toml` 及 `tests/realworld-app/Cargo.toml`）：

```toml
[patch.crates-io]
libc = { path = "/path/to/sylixos-toolchain/libc" }
cc = { path = "/path/to/sylixos-toolchain/crates/cc" }
getrandom_02 = { package = "getrandom", path = "/path/to/sylixos-toolchain/crates/getrandom-0.2" }
getrandom_03 = { package = "getrandom", path = "/path/to/sylixos-toolchain/crates/getrandom-0.3" }
getrandom_04 = { package = "getrandom", path = "/path/to/sylixos-toolchain/crates/getrandom-0.4" }
socket2 = { path = "/path/to/sylixos-toolchain/crates/socket2" }
mio = { path = "/path/to/sylixos-toolchain/crates/mio" }
tokio = { path = "/path/to/sylixos-toolchain/crates/tokio" }
parking_lot_core = { path = "/path/to/sylixos-toolchain/crates/parking_lot_core" }
num_cpus = { path = "/path/to/sylixos-toolchain/crates/num_cpus" }
```

## 环境变量

| 变量 | 适用范围 | 说明 |
| --- | --- | --- |
| `SYLIXOS_BASE` | 链接器 / 构建 / 校验 | 必填，SylixOS Base 根目录路径 |
| `SYLIXOS_CC` | 链接器 / `abi-probe` / `check-elf` | 可选，`aarch64-sylixos-elf-gcc` 路径；未设置时依次搜索 `PATH` 与 `/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin` |
| `SYLIXOS_BASE365` | `check-elf` / `abi-probe` | 可选，指定 `ecs365` 基线 Base 目录 |
| `SYLIXOS_BASE390` | `check-elf` / `abi-probe` | 可选，指定 `ecs390` 基线 Base 目录 |
| `SYLIXOS_TOOLCHAIN_BIN` | `check-elf` / `abi-probe` | 可选，指定包含 `aarch64-sylixos-elf-*` 的目录 |
| `CARGO_BIN` | `build-toolchain.sh` / `abi-probe` | 可选，指定宿主机 `cargo` 二进制路径（默认解析 `PATH` 中的真实 `cargo`） |

## 从源码构建与复现

### 应用上游补丁

`patches/` 目录包含可独立复现的全部改动，基准上游 commit 记录在 `patches/BASE_REVS.txt`：

- `patches/libc.patch`（基于 `rust-lang/libc` tag `0.2.192`）
- `patches/rust.patch`（基于 `rust-lang/rust` tag `1.100.1`）
- `patches/backtrace.patch`（基于 `rust-lang/backtrace-rs`，对应 `rust/library/backtrace` 子模块）

将 `libc/` 与 `rust/` 放在同一父目录下，分别检出 `patches/BASE_REVS.txt` 对应 commit 后执行：

```bash
git -C libc apply /path/to/patches/libc.patch
git -C rust apply /path/to/patches/rust.patch
git -C rust/library/backtrace apply /path/to/patches/backtrace.patch
```

在 `rust/bootstrap.toml` 中配置宿主机 `rustc`/`cargo` 与目标工具链：

```toml
change-id = "ignore"

[llvm]
download-ci-llvm = "if-unchanged"

[build]
rustc = "/path/to/host/rustc"
cargo = "/path/to/host/cargo"
local-rebuild = true
submodules = false
optimized-compiler-builtins = false
host = ["x86_64-unknown-linux-gnu"]
target = ["x86_64-unknown-linux-gnu", "aarch64-unknown-sylixos"]

[rust]
channel = "nightly"
deny-warnings = false

[target.aarch64-unknown-sylixos]
cc = "aarch64-sylixos-elf-gcc"
cxx = "aarch64-sylixos-elf-g++"
ar = "aarch64-sylixos-elf-ar"
ranlib = "aarch64-sylixos-elf-ranlib"
linker = "aarch64-sylixos-rust-ld"
```

### 构建与打包脚本

`tools/build-toolchain.sh` 负责构建 stage1 工具链、校验 `.rlib`/`.rmeta` 配对与动态库 `rpath`、写入 `dist/aarch64-unknown-sylixos-toolchain`，并默认生成 `dist/rust-sylixos-aarch64-x86_64-linux.tar.gz` 及 `.sha256`：

```bash
SYLIXOS_BASE=/path/to/sylixos-base bash tools/build-toolchain.sh
```

常用选项：

- `--pack-only`：复用已构建好的 `rust/build/host/stage1` 直接打包，免重跑全量 `x.py`
- `--no-link`：跳过 `rustup toolchain link sylixos`
- `--tarball` / `--no-tarball`：开启（默认）或跳过生成 `.tar.gz` 与 `.sha256`
- `--strip` / `--no-strip`：对宿主机 ELF（`rustc`、`rustdoc`、`cargo`、`librustc_driver`、`libLLVM` 等）执行 `strip --strip-unneeded` 以缩减发布包体积（默认不 strip）

## 校验工具

### ELF 与符号基线检查 (`tools/check-elf.py`)

验证产出的板端二进制是否满足 SylixOS ARM64 加载约束：ELF64 / AArch64 / `ET_DYN`、`PT_LOAD` 64KB 对齐、无 `PT_GNU_RELRO` / `PT_GNU_EH_FRAME` / `.eh_frame_hdr` / `DT_GNU_HASH` / `.gnu.version*`、反汇编中无 `x18`/`w18` 寄存器和 LSE outline-atomic 调用、`app` 必须依赖 `libvpmpdm.so` 而 `cdylib` 禁止依赖 `libvpmpdm.so`，以及全部未定义动态符号落入指定 Base 基线交集内。

```bash
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py path/to/app

python3 tools/check-elf.py \
  --base365 /path/to/base-ecs365 \
  --base390 /path/to/base-ecs390 \
  path/to/app path/to/libplugin.so
```

也可通过重复 `--base <path>` 或设置 `SYLIXOS_BASE365`、`SYLIXOS_BASE390` 指定多基线交集。

### C / Rust ABI 一致性探针 (`tools/abi-probe/run.py`)

编译 C 与 Rust 探针目标文件并逐项比对 `.rodata` 中导出的结构体大小、字段偏移、对齐及系统常量值：

```bash
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py

python3 tools/abi-probe/run.py \
  --base365 /path/to/base-ecs365 \
  --base390 /path/to/base-ecs390
```

## 已知平台边界

- **`panic = "abort"`**：`aarch64-unknown-sylixos` 固定采用 `abort` 策略，不支持栈展开（`unwind`）；`std::backtrace` 默认启用基于 `dladdr` 的完整回溯。
- **带 `std` 的 `cdylib` 不可 `dlclose`**：`cdylib` 产物不链接 `libvpmpdm.so`（依赖宿主进程符号），但包含 `std` 全局状态与模拟 TLS（emulated TLS），可正常 `dlopen`/`dlsym`，运行期禁止调用 `dlclose` 卸载。
- **Unix Domain Socket 差异**：SylixOS 下 `AF_UNIX` 套接字在超时选项（`SO_RCVTIMEO`/`SO_SNDTIMEO`）、`MSG_PEEK` 语义及 vectored I/O（`readv`/`writev`，`std` 对 `FileDesc::read_vectored` 已回退为单缓冲读取）上与 Linux 存在差异，移植代码应避免依赖这些边界行为。
- **`VPROC_EXIT_FORCE` 与线程收口**：SylixOS 默认 `VPROC_EXIT_FORCE=0`，常规 `main` 返回时若有未退出的后台线程可能阻塞进程结束。`std::process::exit` 已内部设置 `LW_VPROC_EXIT_FORCE` 以立即退出；业务程序应先完成 CLI 参数解析，再显式构造并在退出前关闭异步运行时（如 `tokio::runtime::Builder`）和后台线程，不要用 `#[tokio::main]` 直接包裹 `clap::Parser::parse()`。
- **无 `fork()` 与 `CommandExt::pre_exec`**：SylixOS 不支持 `fork()`（返回 `ENOSYS`），`std::process::Command` 基于 `posix_spawn` 实现，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`。
