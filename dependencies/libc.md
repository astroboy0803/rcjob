# libc

## 基本資訊

| 項目 | 內容 |
|---|---|
| 類別 | Rust 直接依賴 |
| 精確版本與來源 | `libc@0.2.191`（已鎖定於 `Cargo.lock`；`https://crates.io/crates/libc`） |
| 用途 | 安裝 `SIGINT`／`SIGTERM` 處理函式，以及把 `SIGTERM` 轉送給 rclone 子程序 |
| 查證方式與日期 | `2026-12-22`；crates.io 官方資訊查核，`Cargo.lock` 鎖定並完成 `cargo test --locked` 與 Clippy |

### 官方文件

- `https://crates.io/crates/libc`
- `https://docs.rs/libc`

### 已核對契約與限制

- 標準庫無法安裝訊號處理函式，也無法對子程序送出 `SIGKILL` 以外的訊號；中斷時讓 rclone 正常收尾（bisync 會留下鎖檔）需要這兩項能力。
- 只使用 `signal`、`kill`、`SIGINT`、`SIGTERM`；處理函式只寫入原子變數，符合 async-signal-safe 限制。
- 僅支援 Unix（macOS、Linux）。

### 適用 Patch

無

## 基本使用方式

```rust
unsafe { libc::signal(libc::SIGTERM, handler as libc::sighandler_t) };
unsafe { libc::kill(child_pid as libc::pid_t, libc::SIGTERM) };
```
