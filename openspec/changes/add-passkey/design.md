# Design

## Context

当前系统（见已归档 `2026-10-29-bootstrap-e2ee-backup-mvp/design.md` D4/D5）采用双路径包裹主密钥（MK）：
- 密码路径：`password ──Argon2id──▶ root ──HKDF("bk/v1/pwd-wrap")──▶ pwd_wrap ──AEAD("bk/v1/mk")──▶ wrapped_mk`
- 恢复路径：`rk (32B) ──HKDF("bk/v1/rk-wrap")──▶ rk_wrap ──AEAD("bk/v1/mk-recovery")──▶ recovery_wrapped_mk`

Passkey（WebAuthn）本身只提供非对称签名认证，不能直接作为对称加密密钥；但 WebAuthn Level 3 的 **PRF 扩展**允许认证器使用凭证私有的 256 位对称密钥 `cred_random_secret` 对输入盐计算 `HMAC-SHA256`，从而为端对端加密应用提供可用于解包 MK 的高熵密钥材料。

## Goals / Non-Goals

**Goals：**
- 在不改变任何已上传文件加密格式的前提下，增加第 3 条 MK 包裹路径（Passkey PRF 路径）。
- 支持无密码、无需输入邮箱的一键 Passkey 登录（Discoverable Credential）；支持 PRF 的设备同时完成 MK 解包，直接进入文件页。
- 服务端仅依赖现有 PostgreSQL 存储凭证与短期挑战，不引入 Redis 等新基础设施。
- Web 与 Apple 原生端（macOS / iOS）共享同一套服务端协议与 `crypto-core` 包裹格式。

**Non-Goals：**
- 纯 Passkey 无密码注册（账号仍保留密码 + 恢复密钥作为兜底）。
- 跨平台非 Apple 桌面端（Windows WebAuthn 原生弹窗）暂不纳入本 change（Windows 可继续使用密码 + DPAPI 保持解锁，或通过 Web 端使用 Windows Hello Passkey）。

## Decisions

### D1：Passkey PRF 密钥派生与 MK 包裹格式

- **决策**：
  - 在 `crypto-core` 中**追加**两个不可变域分隔常量（`CIPHERTEXT_FORMAT_VERSION = 0x01` 保持不变）：
    - `HKDF_INFO_PASSKEY_WRAP = b"bk/v1/passkey-wrap"`
    - `AAD_MK_PASSKEY_PREFIX = b"bk/v1/mk-passkey|"`
  - 派生与包裹公式：
    ```text
    passkey_wrap_key = HKDF-SHA256(
        ikm  = prf_output (32B),
        salt = credential_id,
        info = b"bk/v1/passkey-wrap"
    ) -> 32B

    passkey_wrapped_mk = AEAD_XChaCha20Poly1305(
        key       = passkey_wrap_key,
        nonce     = CSPRNG(24B),
        plaintext = MK (32B),
        aad       = b"bk/v1/mk-passkey|" || credential_id
    )
    ```
  - 帧布局沿用 `version(0x01, 1B) ‖ nonce(24B) ‖ ciphertext(32B) ‖ tag(16B)`，总长 73 字节。
- **理由**：
  - 将 `credential_id` 同时纳入 HKDF salt 与 AEAD AAD，使每一把 `passkey_wrapped_mk` 密码学绑定到唯一凭证，即使数据库行被篡改或跨用户/跨凭证移植密文也会在 AEAD 认证阶段直接失败。
  - 沿用 `XChaCha20-Poly1305` 与 `0x01` 帧格式，无需引入新密码学原语或破坏现有格式契约。
- **备选方案**：使用 `AES-256-GCM` 或省略 AAD 中的 `credential_id`。前者增加原语复杂度，后者在数据库被部分篡改时缺少凭证级绑定。
- **风险**：与所有 `0x01` 域常量一样，一经发布永久不可更改。
- **威胁模型影响**：
  - 服务端永远看不到 `prf_output`、`passkey_wrap_key` 或 `MK`，仅保存密文 `passkey_wrapped_mk`。
  - 若攻击者仅攻破服务端数据库，无法解包 `passkey_wrapped_mk`（缺少认证器内部私钥派生的 `prf_output`）。
  - 若用户使用云同步 Passkey（如 iCloud Keychain / Google Password Manager），云账号被接管且服务端数据库同时泄露时，攻击者可利用同步后的 Passkey 派生 `prf_output` 并解包 MK；对极高安全需求的用户，建议使用不可导出的硬件安全密钥（如 YubiKey），并在 UI 风险说明中如实告知。

### D2：Discoverable Login 下的固定 PRF 输入盐

- **决策**：WebAuthn `prf.eval.first` 使用全局固定域分离盐 `SHA-256(b"bk/v1/passkey-prf-salt")`（32 字节），而不是在数据库为每个凭证保存随机 `prf_salt`。
- **理由**：
  - 在无用户名（Discoverable Credential，`allowCredentials: []`）登录场景中，客户端发起 `navigator.credentials.get` 时还不知道用户是谁、也不知道将选中哪个 `credential_id`，因此无法提前从服务端获取 per-credential 的 `prf_salt`。
  - 根据 WebAuthn Level 3 PRF 规范，认证器内部按 `HMAC-SHA256(cred_random_secret, "WebAuthn PRF\x00" || SHA-256(eval.first))` 计算输出，每个凭证拥有独立的 256 位随机密钥 `cred_random_secret`，因此固定 `eval.first` 对不同凭证产生的 `prf_output` 天然相互独立且不可预测，同时实现**单次弹窗完成登录 + MK 解包**。
- **备选方案**：先做一次无 PRF 的 Discoverable 认证拿到 `credential_id`，再向服务端查询 per-credential `prf_salt`，然后要求用户**第二次**触碰/面容验证来计算 PRF。二次弹窗体验极差，且在手机端很容易被用户取消。
- **风险**：如果某个非标准认证器错误地跨凭证共享 `cred_random_secret`，不同凭证会得到相同 `prf_output`；我们在 D1 中将 `credential_id` 写入 HKDF salt 和 AEAD AAD，进一步缓解了这一风险。
- **威胁模型影响**：该固定盐是公开的域分离常量，不包含任何秘密，其熵完全来自认证器硬件/系统钥匙串内的 256 位 `cred_random_secret`。

### D3：Web 主线程与 Web Worker 的密钥边界

- **决策**：
  - 浏览器仅在主线程暴露 `navigator.credentials.create` / `get`（Web Worker 无法调用 WebAuthn API）。
  - 主线程发起 WebAuthn 调用时，将 `prf_output` 的 `ArrayBuffer` 立即通过 `postMessage(msg, [prfArrayBuffer])`（Transferable）转移给 Web Worker 并清空主线程引用；所有 `HKDF` 派生、`wrap_mk_with_passkey`、`unwrap_mk_with_passkey` 全部在 Web Worker 内的 `crypto-wasm` 中完成。
  - **MK、`pwd_wrap`、`rk_wrap`、`passkey_wrap_key` 仍严格遵守“绝不离开 Web Worker”规则**。
- **理由**：在满足浏览器平台限制的同时，将主线程接触敏感材料的时间窗口压缩到 WebAuthn Promise 返回至 `postMessage` 转移的单个微任务周期内，且 Transferable 转移后主线程的 `ArrayBuffer` 立即变为 detached（长度为 0）。
- **备选方案**：在主线程用 WebCrypto 计算 HKDF 并解包 MK 后再传给 Worker。这违反了 `AGENTS.md` “MK 不得通过 postMessage 传给主线程”的硬性规则，直接否决。
- **风险**：恶意浏览器扩展或 XSS 若注入主线程可拦截 `navigator.credentials` 返回值；原有 CSP（`script-src 'self'`）与严格无内联脚本策略继续作为主要防线。
- **威胁模型影响**：维持 MK 只存在于 Web Worker 内存的不变量；即使主线程堆快照被部分读取，detached 后的 `prf_output` 缓冲区已不可读。

### D4：服务端 WebAuthn 实现与挑战持久化

- **决策**：
  - 引入 `webauthn-rs`（启用 `danger-allow-state-serialisation` 或保存序列化挑战状态，仅依赖 `ring` / 标准 RustCrypto，避免引入 `openssl` 系统依赖；若引入新许可证如 `MPL-2.0`，在实现时按 `AGENTS.md` 审查并更新 `deny.toml`）。
  - 在 PostgreSQL 新增 `passkey_challenges` 表存储短期挑战（5 分钟过期），使用 `DELETE FROM passkey_challenges WHERE id = $1 AND purpose = $2 AND expires_at > now() RETURNING ...` 单次原子消费，防止重放攻击，并由后台清理任务定期清理过期记录。
  - 新增 `user_passkeys` 表存储凭证元数据、`credential_json`（或公钥/counter/backup_eligible/backup_state）、`passkey_wrapped_mk BYTEA NULL`、`has_prf BOOLEAN`、`label TEXT`、`created_at`、`last_used_at`。
- **理由**：遵守 `AGENTS.md`“不得引入 Redis 等新基础设施组件”的要求；PostgreSQL 原子 `DELETE ... RETURNING` 天然保证多实例部署下的挑战单次消费与并发安全。
- **备选方案**：进程内 `HashMap` 存挑战。不支持多实例水平扩展且重启丢失，不利于生产部署。
- **风险**：`webauthn-rs` 的签名计数（sign_count）回滚检测在部分云同步 Passkey（如 iCloud Keychain 跨设备使用同一凭证时 counter 固定为 0）中需要正确配置（`webauthn-rs` 默认已按 WebAuthn 规范处理 counter=0 的情况）。

### D5：Passkey 绑定、管理与账号安全策略

- **决策**：
  - **绑定前提**：必须处于已登录且已解锁状态；此外，绑定接口 `/api/v1/auth/passkeys/register/begin` 要求验证当前会话，并建议/要求在请求中携带当前 `auth_key`（或近期密码验证）——权衡 UX 与安全：由于客户端此时已持有解锁后的 MK，要求用户在设置页点击“添加 Passkey”时输入一次当前密码（或验证 `auth_key`）可防止有人趁用户离开电脑未锁屏时悄悄绑定自己的 Passkey。
  - **解绑**：已登录用户可在设置页删除任意 Passkey（需确认；因为账号始终保留邮箱 + 密码 + 恢复密钥，删除全部 Passkey 不会导致账号锁死）。
  - **登录限制**：
    - `/api/v1/auth/passkey/login/begin` 与 `/finish` 与现有 `/auth/login` 共用 IP 限流。
    - 签名验证通过后，按与密码登录完全相同的逻辑检查 `users.status`（`pending` 允许登录进入等待页；`suspended` / `rejected` 返回 `account_suspended` / `account_rejected` 及原因，不创建会话）。
    - Passkey 登录不计入密码错误锁定计数，但若账号当前处于 `locked_until` 锁定期间，是否允许 Passkey 登录？允许 Passkey 登录（因为密码暴力破解锁定针对密码猜测，Passkey 为非对称签名不受影响，且能帮助被恶意输错密码锁定的合法用户正常进入）。

### D6：PRF 不可用时的优雅回退

- **决策**：
  - **注册时**：若认证器未返回 `prf.enabled == true`（或未返回 `prf.results.first`），服务端仍允许完成 Passkey 绑定，记录 `has_prf = false`、`passkey_wrapped_mk = NULL`，前端明确提示“此 Passkey 已绑定，但当前设备/密钥不支持无密码解锁，登录时仍需输入密码（或使用本机生物识别）”。
  - **登录时**：`/auth/passkey/login/finish` 返回会话 Cookie、`has_prf`、以及（当 `has_prf == true` 时）`passkey_wrapped_mk` 和 `credential_id`（用于 HKDF salt 与 AAD）。
    - 若客户端拿到了 `prf_output` 且 `passkey_wrapped_mk` 非空：直接解包 MK，进入文件页。
    - 若未拿到 `prf_output` 或 `passkey_wrapped_mk` 为空：会话已建立，前端/原生端进入**本地解锁页**（展示“已通过 Passkey 登录，请输入密码以解锁加密文件”或原生端触发 Face ID / Touch ID 钥匙串解包）。
- **理由**：Safari / Chrome / Firefox / 硬件密钥 / macOS / iOS 各版本的 PRF 支持度存在差异，必须保证任何支持 WebAuthn 的设备都能完成登录，且绝不因 PRF 不可用导致无法访问数据。

### D7：macOS 与 iOS 原生 Passkey 接入与签名约束

- **决策**：
  - 服务端新增可选配置 `apple_app_ids`（格式 `<TEAM_ID>.<BUNDLE_ID>` 列表）。配置非空时，暴露 `GET /.well-known/apple-app-site-association`（`Content-Type: application/json`，不要求认证、不要求 CSRF 头），返回 `{"webcredentials":{"apps":[...]}}`。
  - `apps/client` 新增原生 Swift 插件/平台通道（macOS 与 iOS 共用一套 `AuthenticationServices` 桥接协议），封装 `ASAuthorizationPlatformPublicKeyCredentialProvider`：
    - 支持注册（`createCredentialRegistrationRequest`）与登录（`createCredentialAssertionRequest`）。
    - 在 macOS 14+ / iOS 17+（SDK 支持 `ASAuthorizationPublicKeyCredentialPRFAssertionInput` / `RegistrationInput` 时）传入 `eval.first` 固定盐并读取 `prfOutput`；在旧系统版本或编译期 SDK 不可用时自动降级为普通 WebAuthn 认证 + 本地解锁。
  - **Important（签名约束）**：`webcredentials:<rp_id>` entitlement 需要 Apple Developer 签名与 Provisioning Profile。对于无开发者的 ad-hoc CI 构建，macOS 端在运行时检测到 Passkey 调用因缺少签名权限失败（`ASAuthorizationError`）时，给出清晰中文提示（引导使用密码 + Touch ID 钥匙串解锁或使用 Web 端 Passkey），不崩溃、不阻塞登录流程。

## Risks / Trade-offs

- **不同浏览器/OS 的 PRF 兼容性碎片化** → 通过 D6 的 `has_prf` 标记与自动回退到本地解锁页完全兜底。
- **macOS/iOS 原生 Passkey 需要域名 HTTPS + AASA + Apple 开发者签名** → 服务端提供 AASA 端点和完整配置文档；未签名构建优雅降级并提示原因。
- **`webauthn-rs` 引入的传递依赖许可证** → 实现第一组前先验证 `cargo deny check`，若有新宽松许可证（如 `MPL-2.0` / `BSD-2-Clause`），在 `deny.toml` 中按规范记录理由并审查。
