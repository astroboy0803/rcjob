# serde / serde_json

## 基本資訊

| 項目 | 內容 |
|---|---|
| 類別 | Rust 直接依賴 |
| 精確版本與來源 | `serde@1.0.230`、`serde_json@1.0.157`（已鎖定於 `Cargo.lock`；`https://crates.io/crates/serde`、`https://crates.io/crates/serde_json`） |
| 用途 | 讀寫 `config.json` 工作清單、`rcjob list --format json` 輸出，以及 coverage 工具解析 LLVM JSON 報告 |
| 查證方式與日期 | `2026-12-22`；crates.io 官方資訊查核，`Cargo.lock` 鎖定並完成 `cargo test --locked` 與 Clippy |

### 官方文件

- `https://serde.rs`
- `https://docs.rs/serde_json`

### 已核對契約與限制

- `serde` 僅啟用 `derive` feature。
- 標準庫沒有 JSON 解析與序列化；設定檔需要穩定、可驗證的格式（含 `deny_unknown_fields`），自行實作易出錯。
- 選用 JSON 而非 TOML／YAML，以免再引入另一個解析 crate。

### 適用 Patch

無

## 基本使用方式

以 `#[derive(Serialize, Deserialize)]` 定義設定檔結構，`serde_json::from_slice` 讀取、`serde_json::to_vec_pretty` 寫出。
