# Spec Delta

## ADDED Requirements

### Requirement: 绑定 Passkey
已登录账号 SHALL 能绑定一个或多个 Passkey（FIDO2 / WebAuthn 凭证）。发起绑定（`register/begin`）MUST 验证当前活跃会话并要求提交当前密码的认证密钥（`auth_key`）完成二次确认（常量时间比对，失败计入限流与锁定）；完成绑定（`register/finish`）MUST 校验单次有效的注册挑战与 WebAuthn 证明，保存凭证 ID、公钥、签名计数器、用户备注名称，以及客户端可选提交的 `passkey_wrapped_mk`（仅当 `has_prf = true` 时非空）。

#### Scenario: 绑定支持 PRF 的 Passkey
- **WHEN** 已登录用户提交正确的当前 `auth_key` 并通过支持 PRF 的认证器完成注册
- **THEN** 服务端保存该 Passkey 及 `passkey_wrapped_mk`（`has_prf = true`），后续可使用该 Passkey 无密码登录并直接解锁

#### Scenario: 绑定不支持 PRF 的 Passkey
- **WHEN** 用户使用不支持 PRF 的认证器完成注册（`has_prf = false`，`passkey_wrapped_mk` 为空）
- **THEN** 服务端仍成功保存该 Passkey，后续可用于无密码登录，但登录后需输入密码（或本机生物识别）解锁

#### Scenario: 绑定时当前密码认证密钥错误
- **WHEN** 用户在 `register/begin` 提交错误的 `auth_key`
- **THEN** 服务端返回 `invalid_credentials`，不生成注册挑战，并将失败计入账号锁定计数

### Requirement: 使用 Passkey 无密码登录
系统 SHALL 支持使用 Passkey 完成登录（`login/begin` 与 `login/finish`），同时支持 Discoverable Credential（无需提前输入邮箱）与指定邮箱两种方式。挑战 MUST 保存在服务端、5 分钟过期且单次原子消费；签名验证通过后 MUST 按与密码登录相同的规则检查账号状态（`pending` 允许登录，`suspended` / `rejected` 拒绝并返回原因），创建新会话（HttpOnly/Secure/SameSite=Strict Cookie），并返回用户资料、邮箱验证状态、`has_prf` 及（若有）`passkey_wrapped_mk` 与 `credential_id`。

#### Scenario: Discoverable Passkey 登录成功（含 PRF）
- **WHEN** 用户不输入邮箱直接点击“使用 Passkey 登录”，并在认证器确认
- **THEN** 服务端验证签名并更新签名计数器与最近使用时间，下发会话 Cookie 并返回 `passkey_wrapped_mk`，客户端解包 MK 后直接进入文件页

#### Scenario: 被停用账号使用 Passkey 登录
- **WHEN** 被停用账号的用户通过 Passkey 签名验证
- **THEN** 服务端返回 `account_suspended` 及停用原因，不创建会话

#### Scenario: 重放已使用的登录挑战
- **WHEN** 客户端使用同一个挑战 ID 再次提交 `login/finish`
- **THEN** 服务端拒绝请求并返回无效或过期挑战错误

#### Scenario: Passkey 登录接口限流
- **WHEN** 同一 IP 在短时间内超过登录接口速率上限调用 Passkey 登录端点
- **THEN** 服务端返回 HTTP 429 并带 `Retry-After` 头

### Requirement: 管理已绑定的 Passkey
已登录用户 SHALL 能查看自己绑定的 Passkey 列表（ID、备注名称、`has_prf`、创建时间、最近使用时间）、重命名备注、以及删除任意已绑定的 Passkey；访问或操作他人的 Passkey MUST 返回 404（与不存在不可区分）。

#### Scenario: 查看与重命名自己的 Passkey
- **WHEN** 用户查询 Passkey 列表并将其中一个重命名为“MacBook Touch ID”
- **THEN** 列表与后续查询均返回更新后的名称

#### Scenario: 尝试删除他人的 Passkey
- **WHEN** 用户 A 请求删除属于用户 B 的 Passkey ID
- **THEN** 服务端返回 404，用户 B 的 Passkey 不受影响

### Requirement: Apple App Site Association 托管
当服务端配置了 `apple_app_ids` 时，系统 SHALL 在 `GET /.well-known/apple-app-site-association` 返回 `application/json` 响应，包含 `webcredentials.apps` 列表，且该路径 MUST NOT 要求登录或 CSRF 自定义头。

#### Scenario: 查询 AASA 文件
- **WHEN** 客户端请求 `GET /.well-known/apple-app-site-association`（已配置 `apple_app_ids`）
- **THEN** 服务端返回 HTTP 200、`Content-Type: application/json`，响应体包含配置的 `webcredentials.apps`
