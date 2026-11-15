# Spec Delta

## ADDED Requirements

### Requirement: Apple 原生 Passkey 认证与绑定
macOS（13+）与 iOS（16+）原生客户端 SHALL 通过系统 `AuthenticationServices`（`ASAuthorizationController`）接入服务端 Passkey 登录与绑定流程；原生层仅负责与系统 Passkey 弹窗交互并将原始断言/注册结果与可选 `prf_output` 传入 `client-core`，`passkey_wrapped_mk` 的生成与解包 MUST 在 `client-core` 内部完成，Dart 界面层 MUST NOT 接触任何密钥材料。

#### Scenario: 原生 Passkey 登录（含 PRF）
- **WHEN** 用户在已正确签名的 macOS 或 iOS 客户端点击“使用 Passkey 登录”并在系统弹窗通过面容/触控验证（系统支持 PRF）
- **THEN** `client-core` 完成登录并解包 MK，客户端直接进入文件页

#### Scenario: 原生 Passkey 登录后回退解锁
- **WHEN** 系统版本或当前 Passkey 不支持 PRF，但用户通过了 Passkey 认证
- **THEN** 会话建立后客户端按本地设置触发 Face ID / Touch ID 钥匙串解包或引导输入密码解锁

#### Scenario: 未配置团队签名的本地/CI ad-hoc 构建
- **WHEN** 用户在未携带有效 Apple Developer Team `webcredentials` 签名的 macOS 构建上点击“使用 Passkey 登录”
- **THEN** 客户端捕获系统权限错误并显示清晰的中文提示（说明需开发者签名或改用密码/Touch ID 解锁），不崩溃且可继续使用密码登录

### Requirement: Apple Associated Domains 配置
macOS 与 iOS 客户端工程 SHALL 在 entitlements 中声明 `com.apple.developer.associated-domains`（`webcredentials:<domain>` 模板占位或构建参数），并在文档中说明与服务端 `apple_app_ids` / `rp_id` 的对应配置方法。

#### Scenario: 构建配置校验
- **WHEN** 检查 macOS 与 iOS 客户端构建配置与交付文档
- **THEN** entitlements 与说明文档包含 `webcredentials` 配置指引，且不影响未签名 CI 构建通过
