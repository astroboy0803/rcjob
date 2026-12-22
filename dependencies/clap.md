# clap

## 基本資訊

| 項目 | 內容 |
|---|---|
| 類別 | Rust 直接依賴 |
| 精確版本與來源 | `clap@4.6.10`（已鎖定於 `Cargo.lock`；`https://crates.io/crates/clap`） |
| 用途 | 解析 `rcjob` 子命令（`run`、`add`、`list`、`remove`、`reset`）、旗標、互斥群組與說明訊息 |
| 查證方式與日期 | `2026-12-22`；crates.io 官方資訊查核，`Cargo.lock` 鎖定並完成 `cargo test --locked` 與 Clippy |

### 官方文件

- crates.io 套件頁：`https://crates.io/crates/clap`
- 官方文件：`https://docs.rs/clap`

### 已核對契約與限制

- 僅啟用 `derive` feature；不啟用 `env`，環境變數由 rcjob 自行讀取以便測試注入。
- 標準庫沒有命令列解析器；子命令、互斥旗標群組與 `--` 之後的原樣參數若自行實作，維護成本高於引入 clap。
- 解析錯誤由 `rcjob` 統一轉換為結束碼 `2`；`--help`、`--version` 回傳 `0`。

### 適用 Patch

無

## 基本使用方式

於 `src/cli/` 使用 `#[derive(Parser)]` 與 `#[derive(Subcommand)]` 定義子命令與參數契約。
