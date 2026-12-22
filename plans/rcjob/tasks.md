# rcjob 執行任務清單

> 僅追蹤未完成待辦；完成項目移除並更新對應正式文件，歷史由 Git 追溯。

## 當前階段：P3（真實 rclone 顯式驗收）

### P3：真實 rclone 顯式驗收（須使用者明示授權）
- [ ] 安裝 rclone（`brew install rclone`），以 `rclone version` 核對版本並更新 [rclone 查證文件](../../dependencies/rclone.md) 的實測版本
- [ ] 執行 `tests/e2e_real_rclone.rs` 的本機路徑顯式測試（不連網）
- [ ] 建立 Google Drive 遠端與專用測試目錄後，執行雲端顯式測試，確認雙向初始化、衝突改名與提示

### P4：公開發布（須使用者明示授權）
- [ ] 確認公司對員工參與開源專案的規定
- [ ] 確認 Homebrew 等套件庫沒有 `rcjob` 撞名，並決定 LICENSE 的版權人名稱
- [ ] 建立 GitHub repo 並推送，確認 CI 通過後建立 `v0.1.0` tag 與 Release

### 待釐清（未定案，不得直接實作）
- 是否提供停用／啟用單一工作（例如 `rcjob disable <工作>`）
- 是否提供全域預設 rclone 參數（例如所有工作共用的 `--exclude .DS_Store`）
- 是否提供機器可讀的同步結果輸出（`rcjob run --format json`）
