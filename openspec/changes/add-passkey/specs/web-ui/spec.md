# Spec Delta

## ADDED Requirements

### Requirement: Web 端 Passkey 登录入口与回退解锁
登录页 SHALL 提供“使用 Passkey 登录”按钮（当浏览器支持 `PublicKeyCredential` 时可用）。点击后应优先触发 Discoverable Credential 认证（携带 `prf` 扩展）；若认证成功且返回 `passkey_wrapped_mk` 并成功解包 MK，直接进入文件页；若凭证不支持 PRF（`has_prf = false` 或认证器未返回 PRF 结果），MUST 过渡到解锁页提示用户输入密码以解包 MK。

#### Scenario: 支持 PRF 的 Passkey 一键登录并进入文件页
- **WHEN** 用户在登录页点击“使用 Passkey 登录”并在支持 PRF 的认证器上完成验证
- **THEN** 浏览器建立会话并在 Web Worker 中解包 MK，自动跳转到文件浏览页，无需输入密码

#### Scenario: 不支持 PRF 的 Passkey 登录后回退密码解锁
- **WHEN** 用户使用 `has_prf = false` 的 Passkey 完成登录
- **THEN** 界面提示“已通过 Passkey 登录，请输入密码解锁加密文件”，输入正确密码后进入文件页

#### Scenario: 用户取消浏览器 Passkey 弹窗
- **WHEN** 用户在浏览器系统弹窗中点击取消
- **THEN** 界面回到登录页并保持可操作状态，不显示误导性的服务端错误

### Requirement: Web 端 Passkey 管理界面
设置页 SHALL 在安全设置区域展示“Passkey”管理面板，允许已解锁用户查看已绑定的 Passkey 列表（备注名称、是否支持无密码解锁、创建时间、最近使用时间）、输入当前密码后绑定新的 Passkey、修改备注名称以及删除 Passkey（需二次确认）；绑定不支持 PRF 的认证器时 MUST 明确提示该 Passkey 仅可用于登录、仍需密码解锁。

#### Scenario: 在设置页绑定新 Passkey
- **WHEN** 用户在设置页点击“添加 Passkey”、输入当前密码与备注名并完成系统认证器弹窗
- **THEN** 新 Passkey 出现在列表中，并正确标注是否支持无密码解锁（PRF）

#### Scenario: 删除 Passkey
- **WHEN** 用户在设置页点击某条 Passkey 的“删除”并在确认框确认
- **THEN** 该 Passkey 从列表移除，后续无法再使用该凭证登录
