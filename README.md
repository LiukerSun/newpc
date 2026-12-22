# NewPC

在新 Windows 电脑上打开一个 EXE，同步常用软件清单，检测已安装的程序，再批量安装缺少的项目。

**[下载 Windows x64 启动器](https://downloads.example.invalid/newpc/NewPC.exe)** · [GitHub 最新版](https://github.com/REPOSITORY_OWNER/newpc/releases/latest) · [软件管理后台](https://downloads.example.invalid/newpc/admin) · [部署指南](deploy/README.md)

## 快速开始

1. 双击 `NewPC.exe`。启动器自动连接 `https://downloads.example.invalid/newpc/`，无需配置地址。
2. 查看「本机检测」列。默认只勾选后台推荐且本机未检测到的软件。用「选择未安装项」批量勾选，或在清单中用空格键切换当前行。手动勾选已安装项会显示「准备重装」。
3. 核对来源和右下角的已选数量，点击「静默安装」。需要系统权限时，请以管理员身份运行。安装结束后会自动重新检测。
4. 后台清单有变更时，点击「同步清单」即可。

检测使用 Windows 卸载记录、常用安装目录和 PATH，结果留在本机。便携版和残留文件可能导致误判。已安装的旧版本不会自动升级。

## 统一安装位置

在启动器顶部输入或浏览选择安装根目录，例如 `D:\Apps`。启动器按后台软件名称分目录，例如 `D:\Apps\Git` 和 `D:\Apps\Clash Verge Rev`。非法字符会替换为下划线，同名目录按清单顺序追加 ` (2)` 等编号。确认安装后会在本机记住根目录。「恢复默认」清空设置。已有软件不会自动迁移。

3.6 起支持上传 MSIX。Codex 桌面版使用 OpenAI.ChatGPT 条目和 OpenAI.Codex 包标识检测，独立于 Codex CLI。启动器从服务器下载并校验后通过 Add-AppxPackage 为当前用户安装。新版和后台读取 apps-v2.json，旧版清单隐藏 MSIX。

设置根目录后，MSIX、Chrome 和未识别到常用目录属性的 MSI 默认跳过。勾选「不支持指定目录时使用厂商默认目录」可允许本批次使用默认位置。根目录留空时全部沿用厂商默认位置。

启动器会向 Inno Setup、NSIS、7-Zip、可识别的 MSI 和 WinGet 传递目标路径。部分安装器可能忽略参数。安装返回成功但目标目录没有文件时会提示异常，不自动重试。已有文件的目录无法据此确认实际安装位置。

## 命令行

在启动器所在目录打开 PowerShell。先检查清单，确认后再安装。

```powershell
# 只检查，不安装
Start-Process .\NewPC.exe -ArgumentList '--check' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 预览各软件目录。改用 --silent 执行，去掉 --allow-default 可跳过已知无法指定目录的项目
Start-Process .\NewPC.exe -ArgumentList '--check --root "D:\My Apps" --allow-default' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 安装后台默认勾选的缺失项，启动器不再询问
$p = Start-Process .\NewPC.exe -ArgumentList '--silent' -Wait -PassThru
$p.ExitCode
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8
```

命令行不读取界面保存的目录，省略 `--root` 时使用厂商默认位置。每次运行覆盖上次日志。退出码 `0` 表示处理成功，包括跳过已安装项。`1` 表示处理失败或因不支持安装参数而跳过。`2` 表示参数错误。Windows 仍可能要求管理员授权。

## 维护软件清单

在可信设备上登录[管理后台](https://downloads.example.invalid/newpc/admin)，点击「搜索 WinGet ID」，输入名称、别名或 ID，例如 `CC Switch` 或 `vscode`。核对发布者和 ID 后点击「添加」，新行默认不勾选。已有行可点击 ID 旁的「查找」填入 ID。搜索结果也支持复制 ID。

仍可用右上角「添加软件」手动填写。设置默认选中状态，如需上传安装包请等待上传完成，再点击「发布清单」。客户端下次同步时生效。

| 安装来源 | 配置方式 |
| --- | --- |
| WinGet | 填写准确的包 ID，留空安装包。需要时自动补装 WinGet，安装时自动接受软件和源协议。 |
| MSI | 上传官方 MSI，启动器使用 `/qn /norestart`。 |
| EXE | 下载校验后识别 Inno Setup、NSIS。其他安装器仅支持下表中的专用参数，无法识别时跳过并记录原因。 |

### 静默安装规则

已上传的安装包不依赖 WinGet。新增 Inno Setup 或 NSIS 软件时，无需在启动器中注册 ID。识别依据是安装包前 8 MiB 的文件特征，实际是否完全静默取决于厂商实现。`--check` 不下载安装包，因此只报告计划，不验证 EXE 类型。

| 软件 | ID | 静默方式 |
| --- | --- | --- |
| Clash Verge Rev | `ClashVergeRev.ClashVergeRev` | `/S` |
| Google Chrome | `Google.Chrome` | `/silent /install` |
| Git | `Git.Git` | Inno Setup |
| Visual Studio Code | `Microsoft.VisualStudioCode` | Inno Setup |
| NVM for Windows | `AuthorSoftware.NVMWindows` | Inno Setup |
| Warp | `Warp.Warp` | Inno Setup |
| 7-Zip | `7zip.7zip` | `/S` |

### 新电脑缺少 WinGet

仅当待安装项依赖 WinGet 且本机缺少其执行别名时，启动器才会为当前用户尝试注册 App Installer。若注册失败，会按[微软文档](https://learn.microsoft.com/windows/package-manager/winget/)通过 PowerShell Gallery 获取 NuGet 提供程序和 Microsoft.WinGet.Client，调用 `Repair-WinGetPackageManager`。已有模块时直接使用。

每批最多尝试一次，等待上限 5 分钟。网络、权限或系统策略可能阻止补装。失败时，相关项目显示错误，后续独立安装包照常处理。已有 WinGet 但软件源异常时不会自动重装。启动器不会更改执行策略或绕过 UAC。

单个安装包最大 2 GiB。运行前会核对 SHA256。清单和安装包默认可公开下载，请核实发布者签名及分发权限。不要上传账号凭据、订阅或私钥。

## 代码导航

| 目录 | 内容 |
| --- | --- |
| [launcher/](launcher/) | Rust 启动器。[界面](launcher/src/ui.rs)、[软件检测](launcher/src/detect.rs)、[清单解析](launcher/src/catalog.rs)、[下载校验](launcher/src/download.rs)、[静默安装](launcher/src/install.rs) |
| [server/](server/) | Node.js 服务。[HTTP 路由](server/server.mjs)、[后台认证](server/auth.mjs)、[清单与文件存储](server/storage.mjs) |
| [server/admin/](server/admin/) | 网页后台、表格编辑、上传进度 |
| [deploy/](deploy/) | Debian 部署指南、打包脚本、systemd 和反向代理配置 |
| [tests/](tests/) | 服务端接口测试和静默安装模拟测试 |
| [.github/workflows/](.github/workflows/) | Windows 构建、测试与自动发布 |

## 本地开发

Windows x64 需要 Rust stable、Node.js 18+ 和可用的 Rust 链接器。MSVC 工具链需要 Visual Studio C++ 构建工具。静默安装测试用 Rust 编译[模拟安装包](tests/fixture.rs)，记录调用参数并在临时目录验证目标路径。

```powershell
# 在仓库根目录运行
.\build.cmd             # 生成 NewPC.exe
.\test.cmd              # 构建并运行全部测试
node deploy/package.mjs # 生成 Debian 部署包，需要 tar
```

本地启动后台时，先设置至少 16 位的环境变量 `ADMIN_PASSWORD`，然后运行 `node server/server.mjs`。打开[本地后台](http://127.0.0.1:8787/admin)，用户名为 `admin`。首次启动将[默认清单](server/apps.json)复制到 `data/`。WinGet 搜索需 Python 3.9+，Windows 使用 `python`，Linux 使用 `python3`。正式启动器始终连接线上地址。

## 自动发布

推送到 `main` 时，只有启动器、Rust 依赖、工具链或构建脚本变更才触发 Windows 编译。也可在 [Actions](https://github.com/REPOSITORY_OWNER/newpc/actions/workflows/release.yml) 手动发布。测试通过后会发布 [NewPC.exe](https://github.com/REPOSITORY_OWNER/newpc/releases/latest/download/NewPC.exe)、[NewPC.zip](https://github.com/REPOSITORY_OWNER/newpc/releases/latest/download/NewPC.zip) 和 [SHA256SUMS.txt](https://github.com/REPOSITORY_OWNER/newpc/releases/latest/download/SHA256SUMS.txt)。可用 `Get-FileHash .\NewPC.exe` 核对同一版本的校验值。

管理页面、服务端和部署脚本改动单独运行 Linux 测试，不自动部署。仅修改文档会跳过两个工作流。

GitHub 下载需要有私有仓库访问权限。服务器 上的启动器单独部署，版本可能与 GitHub 不同。
