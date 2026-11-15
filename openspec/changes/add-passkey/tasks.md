# Tasks

> 迭代流程：按组（`## 1.`、`## 2.` …）依次在独立分支 `impl/group-N-passkey-...` 实现，每组通过全部检查并验收合并后再开始下一组。
> 注：第 1–4 组可在当前主干上直接推进；第 5 组（iOS 原生 Passkey）在 `add-ios-client` 第 1 组启用 `apps/client/ios` 工程后实施。

## 1. 加密核心与 WASM（crypto-core & crypto-wasm）

- [x] 1.1 `crates/crypto-core` 追加不可变域常量 `HKDF_INFO_PASSKEY_WRAP`（`b"bk/v1/passkey-wrap"`）、`AAD_MK_PASSKEY_PREFIX`（`b"bk/v1/mk-passkey|"`）与 `PASSKEY_PRF_SALT_INPUT`（`SHA-256(b"bk/v1/passkey-prf-salt")` 常量），同步更新 `ALL_DOMAIN_STRINGS` 与 `docs/crypto-format.md`（design D1/D2）
- [x] 1.2 实现 `PasskeyPrfOutput` / `PasskeyWrapKey`（实现 `Zeroize`/`ZeroizeOnDrop`，禁止 `Debug`/`Display`/`Serialize`）及 `derive_passkey_wrap_key`、`wrap_mk_with_passkey`、`unwrap_mk_with_passkey`
- [x] 1.3 `crates/crypto-wasm` 暴露 `wrap_mk_with_passkey` 与 `unwrap_mk_with_passkey` 给 Web Worker（确保 `MK` 仍只留在 WASM/Worker 内存）
- [ ] 1.4 单元测试与测试向量：`crypto-core` 固定测试向量、错误 `credential_id` / 篡改密文认证失败测试，以及 `wasm-pack test --headless --chrome crates/crypto-wasm` 往返测试

## 2. 服务端：数据库、配置、WebAuthn 与 AASA

- [ ] 2.1 新增数据库迁移：`user_passkeys`（含 `id`、`user_id`、`credential_id`、`credential_json`、`passkey_wrapped_mk`、`has_prf`、`label`、`created_at`、`last_used_at`）与 `passkey_challenges`（含 `id`、`user_id`、`purpose`、`state_json`、`expires_at`），并更新 `.sqlx` 离线缓存
- [ ] 2.2 接入 `webauthn-rs`（同步审查并按需更新 `deny.toml`），新增服务端配置项 `webauthn_rp_id`、`webauthn_rp_origin`、`webauthn_rp_name` 与可选 `apple_app_ids`；实现 `GET /.well-known/apple-app-site-association`（design D4/D7）
- [ ] 2.3 实现 Passkey 注册接口：`POST /api/v1/auth/passkeys/register/begin`（校验活跃会话 + 当前 `auth_key` 常量时间比对，失败计入锁定）与 `POST /api/v1/auth/passkeys/register/finish`（原子消费挑战、校验证明、保存凭证与可选 `passkey_wrapped_mk`）
- [ ] 2.4 实现 Passkey 登录与管理接口：`POST /api/v1/auth/passkey/login/begin`（支持 Discoverable 与指定邮箱）、`POST /api/v1/auth/passkey/login/finish`（原子消费挑战、校验签名、检查 `pending`/`suspended`/`rejected` 状态、下发会话 Cookie 与可选 `passkey_wrapped_mk`）、`GET /api/v1/auth/passkeys`、`PATCH /api/v1/auth/passkeys/{id}`、`DELETE /api/v1/auth/passkeys/{id}`（含 IP 限流、CSRF 校验与他人资源 404 隔离），更新 `openapi.rs`
- [ ] 2.5 服务端集成测试（真实 PostgreSQL）：覆盖 PRF/非 PRF 注册、错误 `auth_key` 拒绝与锁定计数、Discoverable 登录、挑战重放拒绝、停用/待审核账号处理、跨用户 404 隔离、IP 限流 429 与 AASA 端点

## 3. Web 前端：Worker 桥接、登录与 Passkey 管理

- [ ] 3.1 重新生成 `web/src/api/` 的 OpenAPI 类型；在 `web/src/worker/` 增加 Passkey 注册与登录解包方法，主线程调用 `navigator.credentials` 后以 Transferable `ArrayBuffer` 转移 `prf_output` 到 Web Worker，保证 `MK` 永不离开 Worker（design D3）
- [ ] 3.2 登录页增加“使用 Passkey 登录”入口：支持 PRF 一键登录进入文件页、不支持 PRF 时过渡到密码解锁页、用户取消弹窗时优雅恢复（design D6）
- [ ] 3.3 设置页增加“Passkey 管理”面板：展示列表（备注、是否支持无密码解锁、创建时间、最近使用时间）、输入当前密码绑定新 Passkey（非 PRF 凭证给出明确提示）、重命名、删除确认
- [ ] 3.4 前端测试：Worker 密钥边界与 Passkey 登录/回退/管理组件测试（mock `navigator.credentials`），确保 `npm run typecheck && npm run lint && npm test && npm run build` 全部通过

## 4. 客户端核心与 macOS 原生 Passkey（client-core & apps/client）

- [ ] 4.1 `crates/client-core` 新增 Passkey 协议客户端（`begin/finish` 注册与登录、列表、重命名、解绑）及 `passkey_wrapped_mk` 解包逻辑，桥接层只暴露展示结构、不暴露任何密钥字段
- [ ] 4.2 `apps/client/macos` 新增 Swift `AuthenticationServices` 平台通道（支持注册/登录与 macOS 14+ PRF 扩展读取）及 entitlements 中 `webcredentials` 配置说明；未签名 ad-hoc 构建调用 Passkey 时优雅捕获权限错误并提示中文指引（design D7）
- [ ] 4.3 `apps/client/lib/` 登录页与设置页接入原生 Passkey（含不支持 PRF 时回退 Touch ID 钥匙串或密码解锁），更新桥接边界测试与 Flutter widget 测试

## 5. iOS 原生 Passkey 接入与文档

- [ ] 5.1 （前置：`add-ios-client` 第 1 组完成）在 `apps/client/ios` 接入共享 `AuthenticationServices` Swift 平台通道（iOS 16+ Passkey、iOS 17+/18+ PRF）与 `webcredentials` entitlement，不支持 PRF 时回退 Face ID 钥匙串或密码解锁
- [ ] 5.2 补全 `docs/macos-handoff.md` 与 iOS 验收文档中的 Passkey / Associated Domains / `apple_app_ids` 配置与真机验收清单
