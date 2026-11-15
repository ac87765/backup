# Spec Delta

## ADDED Requirements

### Requirement: Passkey PRF 主密钥包裹
加密核心 SHALL 支持基于 WebAuthn PRF 输出派生 Passkey 包裹密钥并包裹/解包主密钥（MK）。派生 MUST 使用 HKDF-SHA256，以 32 字节 `prf_output` 为 IKM、`credential_id` 为 salt、固定域常量 `bk/v1/passkey-wrap` 为 info；包裹 MUST 使用 XChaCha20-Poly1305（帧格式 `0x01`），AAD MUST 为 `bk/v1/mk-passkey|` 拼接 `credential_id`。`prf_output`、`passkey_wrap_key` 与 `MK` 均 MUST 实现 `Zeroize`/`ZeroizeOnDrop`，且不得派生 `Debug`/`Display`/`Serialize`。

#### Scenario: PRF 包裹与解包往返
- **WHEN** 使用同一组 `prf_output` 与 `credential_id` 包裹 `MK` 后再解包
- **THEN** 解包得到完全一致的 32 字节 `MK`

#### Scenario: 更换 credential_id 后解包失败
- **WHEN** 使用正确的 `prf_output` 但不同的 `credential_id` 尝试解包 `passkey_wrapped_mk`
- **THEN** AEAD 认证失败，不输出任何部分明文

#### Scenario: 固定测试向量校验
- **WHEN** 运行 `crypto-core` 的 Passkey 测试向量测试
- **THEN** 固定输入（`prf_output`、`credential_id`、`nonce`、`MK`）产生的 `passkey_wrap_key` 与密文帧与硬编码期望值逐字节一致

### Requirement: 固定 PRF 输入盐常量
客户端在向 WebAuthn 认证器请求 PRF 评估时 SHALL 使用全局固定的 32 字节域分离盐 `SHA-256("bk/v1/passkey-prf-salt")`，以支持单次弹窗的无用户名（Discoverable Credential）登录与解包。

#### Scenario: 不同凭证使用相同输入盐得到独立输出
- **WHEN** 同一用户绑定两把不同的 Passkey 并均使用该固定输入盐
- **THEN** 两把 Passkey 各自的 `passkey_wrapped_mk` 互不相同，且任一把均无法用另一把的 `prf_output` 解包

### Requirement: Web Worker 密钥边界（Passkey）
在 Web 端使用 Passkey 时，`prf_output` 仅可在主线程接收 WebAuthn 响应的瞬间存在，并 MUST 立即通过 `postMessage`（Transferable `ArrayBuffer`）转移至 Web Worker 后清空主线程引用；`HKDF` 派生、`passkey_wrapped_mk` 生成与解包 MUST 全部在 Web Worker 内的 `crypto-wasm` 中执行，`MK` 与 `passkey_wrap_key` MUST NOT 离开 Web Worker。

#### Scenario: Passkey 登录后检查主线程消息
- **WHEN** 用户在浏览器完成支持 PRF 的 Passkey 登录
- **THEN** `MK` 只存在于 Web Worker 内存中，主线程收到的响应中不包含 `MK` 或 `passkey_wrap_key`
