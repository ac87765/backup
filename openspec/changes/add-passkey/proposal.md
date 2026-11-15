# Proposal

## Why

当前所有客户端（Web、桌面端）均依赖“邮箱 + 密码”完成登录与本地解锁。密码登录在日常使用中有两个痛点：
1. 每次会话失效或刷新页面都需要手动输入至少 12 位的强密码，在移动设备（iOS Safari / 即将开发的 iOS 客户端）和桌面端体验较差；
2. 密码本身存在钓鱼和肩窥风险，而硬件/平台 Passkey（FIDO2 / WebAuthn）绑定域名（RP ID），天然抗钓鱼，并可结合 Face ID / Touch ID / Windows Hello 一键验证。

在端对端加密（E2EE）架构下，服务端不能仅在身份验证后直接下发主密钥（MK）明文。借助 WebAuthn PRF（Pseudo-Random Function）扩展，客户端可以在用户通过 Passkey 验证的同时，从认证器派生出只有设备/云端钥匙串可访问的对称包装密钥，在不向服务端暴露任何密钥材料的前提下实现“一键无密码登录 + 解锁主密钥”；对于不支持 PRF 的浏览器或硬件密钥，则安全回退到“Passkey 登录 + 密码（或本地生物识别钥匙串）解锁”。

## What Changes

- **加密核心（`crypto-core` & `crypto-wasm`）**：
  - 新增 Passkey PRF 密钥派生与主密钥包裹原语：使用固定域分隔常量 `bk/v1/passkey-wrap`（HKDF-SHA256）和 `bk/v1/mk-passkey|`（AEAD AAD，绑定 `credential_id`），生成与解包 `passkey_wrapped_mk`。
  - 保持现有密码路径与恢复密钥路径完全兼容；`CIPHERTEXT_FORMAT_VERSION`（`0x01`）不变，仅追加域常量与固定测试向量。
- **服务端（`crates/server`）**：
  - 新增数据库迁移：创建 `user_passkeys`（保存用户绑定的凭证 ID、公钥、签名计数器、可选 `passkey_wrapped_mk`、PRF 支持标记、用户备注名称、创建时间、最近使用时间）与 `passkey_challenges`（短期单次有效的注册/认证挑战状态，5 分钟过期）。
  - 接入 `webauthn-rs`（需通过 `cargo deny check`），提供 Passkey 注册（begin/finish）、无密码登录（begin/finish，支持 Discoverable Credential 与指定邮箱两种方式）、列表、重命名与解绑接口；受与登录相同的 IP 限流、CSRF 校验与账号状态（`pending` / `suspended` / `rejected`）约束。
  - 新增配置项（`rp_id`、`rp_origin`、`rp_name`、可选 `apple_app_ids`），并在配置了 `apple_app_ids` 时托管 `GET /.well-known/apple-app-site-association`（`webcredentials`），供 iOS / macOS 原生 Passkey 验证域名归属。
- **Web 前端（`web/`）**：
  - 主线程通过 `navigator.credentials.create` / `get`（携带 `prf` 扩展）与认证器交互，并将 `prf_output` 的 `ArrayBuffer` 立即转移（Transferable）到 Web Worker 中的 `crypto-wasm` 派生密钥与包裹/解包 MK；MK 绝不离开 Web Worker。
  - 登录页增加“使用 Passkey 登录”入口；设置页增加“Passkey 管理”（绑定新 Passkey、重命名、解绑、显示是否支持 PRF 快速解锁）。
- **原生客户端（`crates/client-core` & `apps/client`，覆盖 macOS 与 iOS）**：
  - `client-core` 新增 Passkey 注册与登录协议客户端及 `passkey_wrapped_mk` 解包逻辑（平台无关）。
  - `apps/client` 通过平台通道接入 Apple `AuthenticationServices`（macOS 13+ / iOS 16+ 的 `ASAuthorizationController`），支持原生 Passkey 登录与绑定；在支持 PRF 的系统版本上直接解包 MK，不支持 PRF 时回退到密码或本地 Keychain（Touch ID / Face ID）解锁。
  - 在 `apps/client/macos`（及后续 `add-ios-client` 的 `ios/` 工程）配置 `webcredentials:<rp_id>` Associated Domains 权限。

## Non-goals / 不在范围内的内容

- **不支持纯 Passkey 注册（无密码/无恢复密钥账号）**：账号注册仍必须设置强密码并备份恢复密钥，确保所有 Passkey 丢失或平台不支持 PRF 时仍可登录并解密全部数据。
- **不将 Passkey 作为强制双因素认证（2FA 开关）**：本 change 的定位是“无密码快捷登录与解锁”，不新增“密码登录后必须再过一次 Passkey”的策略开关。
- **不支持无 Apple 开发者签名的 macOS 本地 Passkey 调试**：macOS 的 `webcredentials` Associated Domains 依赖 Apple Developer Team ID 签名与 Provisioning Profile，CI 的 ad-hoc 签名产物无法在真实 Mac 上调用系统 Passkey 弹窗（仍可正常使用密码 + Touch ID 钥匙串解锁），完整原生 Passkey 验收需使用已签名的构建。
- **不改变现有文件、文件夹、名称令牌与分块加密格式**：所有已上传数据的加密格式保持 100% 不变。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `user-accounts`：新增 Passkey 绑定、无密码登录（Discoverable / 邮箱）、Passkey 列表/重命名/解绑、挑战过期与限流、Apple App Site Association 托管。
- `client-encryption`：新增基于 WebAuthn PRF 输出的 `passkey_wrap_key` 派生与 `passkey_wrapped_mk` 包裹/解包原语及域常量。
- `web-ui`：新增登录页 Passkey 入口（含不支持 PRF 时的密码解锁过渡页）与设置页 Passkey 管理界面。
- `native-clients`：新增 macOS 与 iOS 原生 Passkey 认证/绑定桥接、Associated Domains 配置与 PRF / 回退解锁流程。

## Impact

- **服务端**：`crates/server/Cargo.toml`（新增 `webauthn-rs`，可能需更新 `deny.toml`）、`migrations/` 新增迁移文件、`crates/server/src/auth/` 与 `config.rs`、`openapi.rs`。
- **加密核心与 WASM**：`crates/crypto-core`、`crates/crypto-wasm`、`docs/crypto-format.md`。
- **Web 端**：`web/src/worker/`、`web/src/auth/`、`web/src/settings/`、`web/src/api/`（重新生成 OpenAPI 类型）。
- **原生端**：`crates/client-core`、`apps/client/lib/`、`apps/client/macos/`（以及 `add-ios-client` 的 `ios/` 工程）。
- **与 `add-native-clients` / `add-ios-client` 的关系**：服务端、加密核心与 Web 端可独立交付；macOS 原生 Passkey 依赖 `apps/client/macos` 已有的工程结构，iOS 原生 Passkey 的平台实现随 `add-ios-client` 工程启用一并落地。
