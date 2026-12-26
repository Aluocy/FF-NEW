# CHIMON 移动端测试

**安卓离线询盘报价版**是独立应用，工程为 `mobile/android-offline`，可在飞行模式下使用，也不读取本页的电脑测试数据。两端出包、测试 APK、覆盖更新和保留台账的流程见[打包手册](BUILD_WORKBENCH.md)。

以下入口都连接到 %LOCALAPPDATA%\ChimonOutreachTest 下的测试数据。Windows 日用版保留自己的数据。每日工作的便签可以在不同客户端读写；询盘仍使用测试工作台的询盘账号及角色权限。

## 电脑上预览

在测试目录分别打开两个 PowerShell 窗口。第一个运行 Windows 测试工作台，等测试窗口打开后，再在第二个构建网页、启动移动测试服务。

```powershell
Set-Location -LiteralPath 'D:\FF\email-test'
npm.cmd run dev:test
```

```powershell
Set-Location -LiteralPath 'D:\FF\email-test'
npm.cmd run build
node mobile/server.mjs
```

浏览器打开 [本机移动入口](http://127.0.0.1:1432/mobile)。访问码在测试目录下的 `.secrets/mobile-test-access.txt`；首次启动自动生成。用浏览器的手机尺寸模式可检查窄屏布局。修改网页后重跑 `npm.cmd run build` 并刷新；调试版 Rust 服务有修改时，等 Windows 测试版重新编译，再重启移动测试服务。

## 在手机上进入

先提供一个手机可访问、证书受系统信任的测试 HTTPS 地址，网关只允许本机回环使用 HTTP。可以配置 `CHIMON_MOBILE_HOST`、`CHIMON_MOBILE_PORT`、`CHIMON_MOBILE_CERT`、`CHIMON_MOBILE_KEY` 启动 HTTPS；也可以让已有的私有 HTTPS 入口代理本机回环服务。证书应匹配访问域名。访问码只交给测试人员，避免把含真实客户资料的测试服务对公网开放。

| 端 | 进入方式 | 当前测试范围 |
| --- | --- | --- |
| 手机网页 | 手机浏览器打开 HTTPS 地址的 `/mobile`，输入访问码。可用浏览器的「添加到主屏幕」；这会添加网页入口。 | 每日便签、询盘工作台、查开发信工作簿和稿件。 |
| Android 联机测试工具 | 旧工程 `D:\FF\email-test\mobile\android` 可另行构建，用 WebView 访问本页的 HTTPS 测试服务。 | 它独立于正式的安卓离线询盘 APK。 |
| iPhone App | 在 Mac 上用 Xcode 创建 SwiftUI App，用 `D:\FF\email-test\mobile\ios\ChimonMobileTest.swift` 替换默认入口，填测试 HTTPS 地址，选择自己的签名团队后运行到测试设备。 | WKWebView 使用同一套手机网页和测试数据。当前仅有入口源码。 |
| 微信小程序 | 用微信开发者工具导入 `D:\FF\email-test\mobile\wechat`，换成实际 AppID；在小程序后台把测试 HTTPS 域名配置为 request 合法域名，点击「预览」后用有权限的微信扫码，填测试域名和访问码。 | 分日期和公司/家记录便签，编辑、删除、完成、置顶和移入选中日期；询盘基础编辑与审核、开发信进度和当前稿件查看。 |

目前已提供电脑本机预览；手机真机入口需要可达的 HTTPS 环境，原生 App 还需构建安装，小程序还需开发者工具和 AppID。小程序的询盘历史、完整字段与富文本界面暂未达到手机网页的范围。Excel 导入、生成、导出、Chrome 扩展和本机配置继续在 Windows 工作台操作。

## 以后修改

修改先在 Windows 测试版验收。用户同意同步后，再检查并更新手机网页、Android/iPhone 容器和微信小程序。改业务规则时优先改共享数据层；网页和 App 复用 Vue 移动界面，小程序使用同一测试数据接口。发布前按实际服务范围核对认证、类目资质、备案和审核；测试网关只用于验收。
