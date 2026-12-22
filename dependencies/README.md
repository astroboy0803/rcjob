# 第三方查證資料

本目錄保存本專案實際依賴的第三方 Rust crate 與外部程式查證文件，規範見[第三方依賴維護](../standards/project/dependencies.md)，文件格式見[查證文件模板](templates/reference.md)。

| 第三方名稱 | 類別 | 狀態 | 查證文件 |
|---|---|---|---|
| rclone（官方執行檔） | 外部同步引擎 | 已依官方文件查證；本機實測待 P3 | [rclone.md](rclone.md) |
| `clap` | Rust 直接依賴 | 已鎖定並完成離線建置 | [clap.md](clap.md) |
| `serde` / `serde_json` | Rust 直接依賴 | 已鎖定並完成離線建置 | [serde.md](serde.md) |
| `libc` | Rust 直接依賴 | 已鎖定並完成離線建置 | [libc.md](libc.md) |
