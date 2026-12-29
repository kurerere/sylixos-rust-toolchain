# 上游官方测试套件双板实测归档

本文档记录 `aarch64-unknown-sylixos` 工具链在 5 大上游测试套（共 200 个 ELF 测试二进制）上的双板实测基线、本轮根因修复与 FAIL -> PASS 回归结果，以及按三类归因整理的预期失败清单。

## 验证环境与基线约束

- 目标开发板：
  - **RK3568J（SylixOS 3.9.1 LTS）**：4 核 ARM64，对应 `ecs365` 符号基线。
  - **RK3588（SylixOS 3.9.0 ECS）**：8 核 ARM64，对应 `ecs390` 符号基线。
- 静态与离线校验：
  - 全部 200 个测试 ELF 启用 `-Zpanic_abort_tests` 交叉编译，并通过 `tools/check-elf.py` 双基线交集符号检查（8,647 符号）。
  - `crates/libc` 通过 `tools/abi-probe/run.py` 四维全量离线校验（1,349/1,349 公开 API 审计覆盖，布局、签名、动态符号错误均为 0）。
- 板端执行约定：使用 `tools/sylixos-test-runner.py` 配合 `--test-threads=1` 在目标默认 `VPROC_EXIT_FORCE=0` 下串行运行；`ring` 缺失的 58 份上游 0.17.14 `.txt` 测试向量与 `parking_lot 0.12.5` 测试源码通过外部缓存叠加构建，不污染仓库。
- `ring` ARM64 硬件密码特征实测：双板执行 `mrs id_aa64isar0_el1` 均返回 `0x0000100010211120`、零 `SIGILL`，硬件 AES/PMULL/SHA2 指令启用（AES-128-GCM 925 / 941 MiB/s，SHA-256 761 / 780 MiB/s）。

## 五大上游测试套双板统计

下表记录首轮全量基线实测结果（各测试二进制均以最终 `test result:` 行为准）；6 项工具链与运行器缺陷修复后的精准回归结果见下一节：

| 测试套 | ELF 数 | RK3568J (3.9.1 LTS) 基线 | RK3588 (3.9.0 ECS) 基线 | 说明 |
|---|---:|---|---|---|
| `coretests` + `alloctests` | 5 | 回归验证（见下节） | 2/5 PASS，4,412P / 138F / 55I | `coretests` 2,766P/24F/5I；`alloctests` 1,646P/114F/48I；2 个 `*_alloc_error` 全 PASS |
| `rust/library/std`（集成 24） | 24 | 22/24 PASS，422P / 15F / 34I | 22/24 PASS，417P / 20F / 34I | 3.9.0 多出 5 项 `sync::oneshot` `MIN_ALIGN=16` 失败（已修） |
| `rust/library/std`（单元 `dylib:std`） | 1 | 374P / 35F / 16I | 377P / 32F / 16I | 425 用例全覆；3.9.0 8 核额外通过 2 项大目录/并发 mkdir 与 `clone_accept_concurrent` |
| `crates/ring`（含 58 `.txt` 向量） | 15 | 15/15 PASS，174P / 0F / 0I | 15/15 PASS，174P / 0F / 0I | 双板全绿，零失败 |
| `parking_lot`（含 6 维压测） | 5 | 4/5 PASS，100P / 9F / 0I | 4/5 PASS，100P / 9F / 0I | `parking_lot_core` 12/12、`parking_lot_stress` 6/6、`issue_{203,392}` 全绿；9F 全为 `panic=abort` |
| `crates/tokio` Tier-1 | 91 | 87/91 PASS，1,051P / 5F / 7I | 88/91 PASS，1,051P / 5F / 7I | 含 `lib:tokio` 与 sync/time/io/macros/rt/task（共 1,063 用例） |
| `crates/tokio` Tier-2 | 39 | 34/39 PASS，138P / 7F / 0I | 27/39 PASS，131P / 14F / 0I | 3.9.0 7 个 `signal_*` 命中 `MIN_ALIGN=16`（已修）；其余 7F 双板一致 |
| `crates/tokio` Tier-3 | 20 | 6/20 PASS，266P / 30F / 1I | 7/20 PASS，266P / 30F / 1I | 含 UDS 6、process 10、`rt_common` 139 用例（双板均 133P/6F） |
| **修前基线合计** | **195 / 200** | **168/195 PASS，2,525P / 101F / 58I** | **165/200 PASS，6,928P / 248F / 113I** | `tokio` 150 ELF 共 1,505 用例：3.9.1 基线 127/150 (1,455P/42F/8I)，3.9.0 基线 122/150 (1,448P/49F/8I) |
| **修后回归合计** | **195 / 200** | **170/195 PASS，2,529P / 97F / 58I** | **175/200 PASS，6,980P / 196F / 113I** | 3.9.0 累计转绿 52 项（10 ELF 转 PASS），3.9.1 对应全部 4 项及 167 项 `corealloc` 回归全绿；`tokio` 修后 3.9.1 达 129/150 (1,459P/38F/8I)、3.9.0 达 131/150 (1,461P/36F/8I) |

## 本轮根因修复与 FAIL -> PASS 回归验证

### 6 项根因修复

1. **`crates/libc` ABI 与符号补齐**：修正 `nl_item` 为 `c_long`；为 `kill`/`sigqueue`/`fgets` 补齐 64 位 ABI 内部包装；补充 `pthread_atfork` 声明；为 `ecs365` 缺失的 `ttyname_r` 建立基线豁免。
2. **内存最小对齐（`rust/library/std/src/sys/alloc/mod.rs`）**：SylixOS 应用堆 `ptmalloc3` 硬编码 `MALLOC_ALIGNMENT = 8`，原 `aarch64` 分支 `MIN_ALIGN = 16` 导致 16B 对齐请求（`u128`、`BTreeMap` 节点、`signal-hook-registry` 等）走 `malloc` 触发未对齐 UB（3.9.0 基线累计命中 46 例失败）。将 `target_os = "sylixos"` 归入 `MIN_ALIGN = 8` 后，所有 `align >= 16` 请求统一走 `posix_memalign` 与 `realloc_fallback`。
3. **伽马函数域错误与 `errno` 保护（`rust/library/std/src/sys/cmath.rs`）**：SylixOS GCC 静态 Newlib `libm.a` 的 `e_tgamma.o`/`ef_tgamma.o` 未对负整数与 `-inf` 返 `NaN`，且 `wf_tgamma.o` 对有限输入误写 `errno = ERANGE`。在 `std/src/sys/cmath.rs` 为 `sylixos` 包装 `tgamma`/`tgammaf`（拦截 `-inf` 与负整数返 `NaN`，保留 `±0.0 -> ±inf`，`tgammaf` 经 `tgamma(n as f64) as f32` 计算）。
4. **退出状态字信号污染还原（`rust/library/std/src/sys/process/unix/sylixos.rs`、`tools/sylixos-test-runner.py`）**：SylixOS `LW_VPROC_EXIT_FORCE` 清理子线程产生 `0x09XX`，非主线程调 `exit(code)` 经 `sigqueue(..., SIGTERM, code)` 产生 `0x0fXX`，而真实外部 `kill -KILL`/`kill -TERM` 低字节恒为 `0x01`（`0x0901`/`0x0f01`）。扩展 `ExitStatus` 与 runner 还原 `0x0900`/`0x0902..=0x09ff` 与 `0x0f00`/`0x0f02..=0x0fff`，保留 `0x0901`/`0x0f01` 真实信号语义。
5. **`mio` poll 批量上限与防饥饿（`crates/mio/src/sys/unix/selector/poll.rs`）**：删除无视调用方容量的 `events.reserve(num_fd_events)`，前置 `max_events == 0` 早返回，引入 `next_poll_idx` 对连续 `poll_fds` 做环形轮转扫描，并保持未输出就绪 fd 的关注掩码与延迟关闭状态以保证下次 `poll` 可见。
6. **板端测试执行器稳定性加固（`tools/sylixos-test-runner.py`）**：失败二分阶段若用户未指定 `--test-threads` 自动追加 `--test-threads=1`，避免多线程并发 `abort()` 触发不可杀 `STAT=SEM, SAFE=YES` 残留；超时强杀后若检测到仍有存活进程引用远端 ELF，保留该 ELF 不 `unlink` 并告警，防止 ramfs 复用 `st_ino` 命中 `LW_LD_VMSAFE_SHARE` 污染后续上传的二进制。

### 双板 FAIL -> PASS 回归与边界探针结果

以下 16 个修复后独立编译的 ELF 均通过双基线 `tools/check-elf.py` 并在双板全部转绿（双板测后 `tmp ls == []`、`VPROC_EXIT_FORCE=0`、零孤儿进程）：

| 回归项 | 对应修复 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) |
|---|---|---|---|
| `fix-boundary-probe`（对齐矩阵 / `gamma`+`errno` / `mio` 轮转 / `ExitStatus` 边界） | 修复 2/3/4/5 | PASS（4/4） | PASS（4/4） |
| `lib:alloctests` `test_iter_mut_mutation` | 修复 2 | 1/1 PASS | 1/1 PASS |
| `test:alloctests` `correct_u128_*` + `overaligned` | 修复 2 | 16/16 + 3/3 PASS | 16/16 + 3/3 PASS |
| `test:coretests` `num::cast::test_bounded_cast_*` | 修复 2 | 144/144 PASS（含原 14F） | 144/144 PASS（含原 14F） |
| `test:coretests` `num::floats::gamma::test_{f16,f32,f64}` | 修复 3 | 3/3 PASS | 3/3 PASS |
| `std` `test:sync` 5 项 `oneshot::*` | 修复 2 | 5/5 PASS | 5/5 PASS |
| `lib:tokio` `busy_turn_takes_busy_batch` + `does_not_register_signal_if_queue_empty` | 修复 5 + 2 | 2/2 PASS | 2/2 PASS |
| `tokio` `test:process_stdin_shutdown` | 修复 4 + 2 | 4/4 PASS | 4/4 PASS |
| `tokio` 7 个 `signal_*` ELF | 修复 2 | 7/7 PASS | 7/7 PASS |
| `tokio` `test:rt_local`（含 `test_spawn_local_panic` `0x0f32`） | 修复 4（runner） | 9/9 PASS（`client`/`cli`/`log_stream`） | 9/9 PASS |

专项边界探针 `fix-boundary-probe` 覆盖明细：
- 对齐矩阵：`align ∈ {1,2,4,8,16,32,64,4096,131072}` × `size ∈ {1,7,16,64,4096,163840}` 在主 arena 与 6 并发子线程非主 arena 下执行 `alloc`/`alloc_zeroed`/`realloc`（含跨 128 KiB mmap 阈值扩缩容）/`dealloc`，逐次校验对齐与字节保真。
- 伽马函数：`f16`/`f32`/`f64` 全特殊值（`±0.0`/`-1.0`/`-2.0`/`-inf`/`+inf`/`NaN`/常规点）精确匹配，且有限输入前后 `errno` 严格为 `0`。
- `mio` 轮转：`Events::with_capacity(0)` 早返回不消费；`Events::with_capacity(2)` 对 5 个就绪 `UnixStream` 严格返回 `[2,2,1]` 且不扩容；5 轮 `reregister` 压测 5 个 Token 各精确服务 2 次。
- `ExitStatus` 位模式：`0x0000`/`0x002a`/`0x0900`/`0x0932`/`0x0901`/`0x0f00`/`0x0f32`/`0x0f65`/`0x0f01`/`0x0601` 全部 10 组边界精确匹配。

## 预期失败三类归因清单（修复后剩余项）

上述 6 项修复合入后，5 大上游测试套无遗留工具链或补丁功能缺陷。剩余预期失败分为以下三类：

### 一、SylixOS 内核 / 协议栈 / VFS 差异

| 模块与用例 | 现象 | 内核根因与源码定位 |
|---|---|---|
| `std::fs::tests::set_get_unix_permissions` | `chmod(dir, 0)` 后 `stat` 仍返回 `0o400` | `/tmp` ramfs 对目录保留最低读权限位 |
| `std::fs::tests::test_fs_set_times_nofollow` | 返回 `ErrorKind::Unsupported` | SylixOS 仅提供 `utimes`（`system/ioLib/ioDir.c:494`），无 `utimensat`/`lutimes`；`std/src/sys/fs/unix.rs:2295` 正确返 `Unsupported`，上游测试白名单未列 `sylixos` |
| `std::fs::tests::test_rename_symlink` | 重命名悬空符号链接返 `ENOENT` | SylixOS VFS `rename` 解引用末级符号链接 |
| `std::os::unix::fs::tests::test_mkfifo` | 返回 `ENOSYS (71)` | 内核/ramfs 未实现 POSIX named FIFO |
| `std::net::{tcp,udp}::tests::bind_error` | `bind("1.1.1.1:9999")` 返回 `Ok` | SylixOS lwIP 允许绑定非本机地址，不返 `EADDRNOTAVAIL` |
| `std::net::tcp::tests::connect_error` | 连接 `0.0.0.0:1` 返 `ECONNRESET (54)` | lwIP 返回 `ConnectionReset`，不在测试预期集合中 |
| `std::net::tcp::tests::clone_accept_concurrent` | 3.9.1 LTS 返 `ENOBUFS (55)`（3.9.0 通过） | lwIP 对同一监听 socket 双线程并发 `accept` 的缓冲/邮箱限制 |
| `std::os::unix::net::tests::{timeouts,test_read_timeout,test_read_with_timeout,test_unix_stream_timeout_zero_duration}`、`tokio::tcp_accept_ready::unix_accepted_stream_reads_without_an_event` | 单线程先 `connect` 后 `accept` 阻塞超时 | SylixOS `AF_UNIX SOCK_STREAM` `connect()` 同步等待 `accept()` 握手（同 Cygwin）；另 `net/lwip/unix/af_unix.c:1784` 超时返 `0` 而非 `-1` |
| `std::os::unix::net::tests::test_unix_stream_peek` | 写入 4 字节后 `peek(&mut [0; 10])` 返回 `10` | 内核 `net/lwip/unix/af_unix.c:1742` 在 `MSG_PEEK` 未出队情况下仍因 `UNIQ_pmonoHeader != NULL` 跳转 `__recv_more` 重复拷贝至填满缓冲区 |
| `std::os::unix::net::tests::vectored` | `read_vectored` 首段读 6 字节返回 `6`（测试断言 `12`） | SylixOS `system/ioLib/ioInterface.c:1010` `readv` 循环强制填满所有 `iovec` 导致阻塞 socket 死锁，故 `std/src/sys/fd/unix.rs:144` 正确回退 `default_read_vectored` |
| `tokio::tcp_socket::{reuseport,send_buffer_size}` | `ENOPROTOOPT (42)` / 固定 `131070` | lwIP 不支持 `SO_REUSEPORT`，且 `SO_SNDBUF` 不可缩小于固定缓冲配置 |
| `tokio::udp::send_to_recv_closed_returns_err` | `recv` 5s 超时未收到错误 | lwIP 不向 connected UDP socket 传递 ICMP Port Unreachable |
| `tokio::tcp_stream::{try_read_buf,try_read_write}`、`tokio::uds_stream::{try_read_buf,try_read_write,poll_write_ready}` | `is_read_closed()` 循环等待超时 | SylixOS 无 `POLLRDHUP`/`EPOLLRDHUP`，对端半关闭不触发 `is_read_closed()`；`af_unix` 非阻塞写满行为存在差异 |
| `tokio::uds_cred`（2 项） | `SO_PEERCRED is not available` | 内核未提供 Linux `SO_PEERCRED` 选项 |
| `tokio::uds_split::split` | 读端收到空切片 `[]` 而非 `b"B"` | 内核 `net/lwip/unix/af_unix.c:780,1706` 收到对端 `SHUT_WR` 后置位 `SHUTD_R` 且在读取前直接返 EOF，丢弃队列中未读字节 |
| `tokio::uds_stream::epollhup` | 返回 `ENOTCONN`（测试预期 `ConnectionRefused`/`ConnectionReset`） | `af_unix` 监听关闭后返回错误码差异 |
| `tokio::uds_datagram::{try_send_recv,try_recv_buf}_never_block` | 队列满时 `try_send` 返回 `Ok(0)` 而非 `WouldBlock` | `af_unix` 非阻塞 `SOCK_DGRAM` 写满返回值差异 |
| `tokio::fs_try_exists::try_exists` | 目录 `0o244` 下仍可 `stat` | 板端以 UID 0 运行，root 权限模型同 FreeBSD root |
| `std::test:thread::sleep_very_long`、`tokio::rt_unstable_eager_driver_handoff::deadlocks_consistently`、`tokio::rt_common::*::shutdown_timeout{,_0}`（6 项） | 单测已输出 `ok`，进程退出时阻塞超时 | `VPROC_EXIT_FORCE=0` 下主线程等待遗留阻塞后台线程不强杀 |

### 二、`panic=abort` 目标测试假设

目标采用 `panic=abort`，以下依赖 `catch_unwind` 或子线程 `panic!().join().is_err()` 不终止进程的用例必然触发 `SIGABRT`：

- `alloctests`（96 项）：`sort::tests::*` 中 64 项 `panic_observable_is_less_*` 与 32 项 `violate_ord_retain_orig_set_*`。
- `std` `test:sync`（14 项）：`lazy_lock_deref_mut_panic`、12 项 `mpmc`/`mpsc`/`mpsc_sync` `oneshot_*` 与 `rwlock::test_rwlock_max_readers`。
- `std` `dylib:std`（1 项）：`io::stdio::tests::panic_doesnt_poison`。
- `parking_lot`（9 项）：`{fair_mutex,mutex,rwlock}::tests::test_*_arc_access_in_unwind`、`once::tests::{poison_bad,wait_for_force_to_finish}`、`rwlock::tests::test_rw_arc_no_poison_{rr,rw,wr,ww}`。

### 三、Linux 宿主机环境、上游测试白名单与高负载超时假设

- **板端无 `/bin/sh` 及 GNU coreutils（`echo`/`cat`/`sleep`/`true`）**：`std::process::tests::*`（13 项）、`lib:tokio::process::imp::orphan_on_error_tests::build_child_closes_remaining_pipes_when_stdio_registration_fails`（1 项）、`tokio` `process_{smoke,kill_after_wait,issue_8042,arg0,change_of_runtime,issue_42}`（9 项）。不依赖外部 shell 的进程测试（`std` `pipe-subprocess`、`process_spawning`、`tokio` `process_stdin_shutdown`、`process_kill_on_drop`）均通过。
- **依赖源码工作目录 `Cargo.toml`**：`tokio::rt_handle_block_on::*::basic_fs`（3 项，板端运行于 `/tmp` 临时目录）。
- **硬编码 Linux `waitpid` 位布局**：`std::sys::process::unix::common::tests::unix_exit_statuses`（1 项，构造 `exit_code << 8`，而 SylixOS `sys/wait.h` 为 `(sig << 8) | code`，`0x0100` 为 `SIGHUP`）。
- **上游测试 `cfg_attr` 白名单遗漏**：`std::fs::tests::file_lock_{blocking,double,drop,multiple_shared}`（4 项；SylixOS `flock` 实际成功未 panic，反被上游默认 `#[should_panic]` 判为失败；另 `file_lock_dup` 因内核 `dup` 关原 fd 释放 `flock` 触发断言而恰好满足 `should_panic`）。
- **debug 模式高负载耗时超过单步默认超时**：
  - RK3588（3.9.0 ECS）：`coretests` 7 项（`slice::select_nth_unstable` 与 6 项 `slice::split_off_*max_range*` 超 45s）、`alloctests` 1 项（`vec::test_drain_max_vec_size` 超 45s）。
  - RK3568J（3.9.1 LTS，4 核）：`std::fs::tests::{read_large_dir,concurrent_recursive_mkdir}`（2 项，3.9.0 8 核通过；`read_large_dir` 建 32,768 文件撞 ramfs 链表判重）、`tokio::io_read_to_end::read_to_end_doesnt_grow_with_capacity`（1 项，3.9.0 8 核通过）、`tokio::rt_threaded::many_multishot_futures`（1 项，50 万异步任务级联，3.9.0 8 核通过）。
