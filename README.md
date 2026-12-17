# NewPC 3.1.1 · Windows x64

## 从 GitHub 下载

登录有仓库访问权限的 GitHub 账号，打开[最新发布](https://github.com/REPOSITORY_OWNER/newpc/releases/latest)。下载 [NewPC.exe](https://github.com/REPOSITORY_OWNER/newpc/releases/latest/download/NewPC.exe) 即可使用。[NewPC.zip](https://github.com/REPOSITORY_OWNER/newpc/releases/latest/download/NewPC.zip) 另附使用说明。可用 PowerShell 执行 `Get-FileHash .\NewPC.exe`，与同一发布中的 `SHA256SUMS.txt` 对照。

推送到 `main` 后，GitHub Actions 自动编译并测试 Windows x64 版，通过后发布到 Releases。也可在 [Actions](https://github.com/REPOSITORY_OWNER/newpc/actions/workflows/release.yml) 选择 `main` 手动运行。每次发布的标签包含 Cargo 版本号、运行编号和尝试次数。此流程仅发布到 GitHub，不更新 服务器。

## 使用启动器

启动时和同步清单时会检查当前用户及系统的 32/64 位卸载记录。常见软件还会检查安装目录和 PATH，检测在本地完成。已检测到的项目默认不勾选，命令行 --silent 也跳过这些项目。图形界面可手动勾选重装，点击“选缺失 / 清空”可批量选择未检测到的项目。检测不比较新旧版本，便携版、自定义名称和残留记录可能导致误判。安装批次结束后会重新检测。

Rust 启动器可直接运行。双击打开图形界面，勾选后确认安装。需要系统权限时请先以管理员身份打开终端。请只在可信目录运行，核对服务器清单。静默模式不会再询问是否信任软件来源。

```powershell
# 只检查清单和参数映射
Start-Process .\NewPC.exe -ArgumentList '--check' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 按后台已发布的默认勾选项安装
$p = Start-Process .\NewPC.exe -ArgumentList '--silent' -Wait -PassThru
$p.ExitCode
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8
```

退出码 0 表示选中任务返回成功，1 表示有失败或跳过，2 表示参数错误。每次命令行运行覆盖上次日志。WinGet 使用 --silent 并接受软件和源协议。MSI 使用 /qn /norestart。EXE 根据 ID 匹配官方安装器。ClashVergeRev.ClashVergeRev 和 7zip.7zip 使用 /S，Google.Chrome 使用 /silent /install，Git.Git 和 Microsoft.VisualStudioCode 使用 Inno Setup 静默参数。只上传对应的官方安装包。未知 EXE 跳过。Windows 仍可能要求权限，安装器可能不支持静默或另起进程，启动器不会绕过权限检查。测试用模拟程序验证参数，未代替真实软件验收。
## Debian 部署

默认地址为 https://downloads.example.invalid/newpc/ 。保留原站点，复用 OpenResty TLS 配置。以下命令在 Debian 主机上以 root 运行，要求 Node.js 18+、systemd，且本机 8787 端口空闲。先检查 /opt/newpc、/etc/systemd/system/newpc.service 和 /var/lib/newpc，避免与旧服务重名。
```sh
apt update
apt install -y nodejs openssl curl
node -v
mkdir -p /opt/newpc
tar --no-same-permissions -xzf NewPC-server.tar.gz -C /opt/newpc
install -m 644 /opt/newpc/newpc.service /etc/systemd/system/newpc.service
(umask 077; test -e /etc/newpc.env || printf 'ADMIN_PASSWORD=%s\n' "$(openssl rand -hex 24)" > /etc/newpc.env)
systemctl daemon-reload
systemctl enable --now newpc
systemctl status newpc --no-pager
curl -f http://127.0.0.1:8787/apps.json
```

备份现有 OpenResty 站点配置。在 downloads.example.invalid 的 HTTPS server 块内加入 newpc.location.conf 中的两个 location，保留 proxy_pass 末尾斜杠。若 OpenResty 在容器中，容器的 127.0.0.1 不一定指向宿主机，请使用实际可达的受限内网地址。检查配置后平滑重载。不要将 8787 暴露到公网。验证 https://downloads.example.invalid/newpc/apps.json 返回 JSON。使用可信终端读取 /etc/newpc.env 内的后台密码。
在自己的可信设备上访问 https://downloads.example.invalid/newpc/admin ，用户名 admin，密码为上述文件等号后的值。使用浏览器 HTTP Basic 登录。避免在公用电脑登录后台。改密码后执行 systemctl restart newpc。日志用 journalctl -u newpc 查看。

## 发布软件

1. 默认 7 项走 WinGet。后台选择“上传安装包”，上传官方 Windows EXE 或 MSI，建议用完整离线安装包。不要把 ZIP 或脚本改名成 EXE。Codex CLI 的命令行二进制直接运行不会自动安装，可保留 WinGet 或使用正规安装程序。
2. 添加软件时填写名称和唯一 ID。服务器文件可用自定义 ID，例如 Team.Editor。需要 WinGet 时必须填写准确包名。设置默认选中和可选官网。
3. 等上传完成后点“发布清单”。同一安装包按 SHA256 去重。上传失败保留旧来源。多个标签页同时修改时，过期版本无法覆盖新清单。
4. 从 https://downloads.example.invalid/newpc/NewPC.exe 下载启动器。图形界面和命令行均固定连接 https://downloads.example.invalid/newpc/ ，忽略旧版 server.txt。点击底部“同步清单”可重新获取清单和检测本机。
5. 勾选软件，核对来源后点击安装。服务器安装包使用上述静默参数。WinGet 模式会自动接受软件及源协议。WinGet 源故障时使用服务器包或官网。安装器退出码 0 只表示该进程正常退出，部分安装器会另起进程。成功下载的文件留在 %TEMP% 下的 NewPC-* 目录，安装完成后可清理。

## 运维与边界

- 默认清单、启动器和安装包可公开读取。只放有分发权的公开软件。含内部软件时，用 VPN 或反向代理限制整个站点访问。不要上传订阅、令牌、SSH 私钥或个人配置。
- 仅使用信任的服务器和软件发布者。发布前核对官方签名。SHA256 能检测下载损坏，无法防止被入侵的服务器同时替换清单和文件。启动器未做代码签名。
- systemd 将清单和安装包保存在 /var/lib/newpc，升级前备份此目录。移除条目或更换包不会删除旧文件。检查 files 下不再被 apps.json 引用的文件，确认无客户端下载后手动清理。修改 /opt/newpc/apps.json 只影响首次初始化。
- 本工具不导入 Clash 订阅，不配置账号或凭据。Codex 默认使用 CLI，Clash 默认使用 Clash Verge Rev。

## 开发和验证

Windows 安装 Rust stable x64（GNU 或已安装 C++ 工具的 MSVC），运行 build.cmd 构建 NewPC.exe。安装 Node.js 后运行 test.cmd，使用 18987 端口和临时目录测试服务端及 Windows 客户端，仅执行临时构建的模拟安装包。旧 C# 源码保留用于回归测试。Linux 可在包含 NewPC.exe 的目录运行 node test.mjs 测试服务端。

本地开发设置 ADMIN_PASSWORD（至少 16 位）后运行 node server.mjs，访问 http://127.0.0.1:8787/admin 。本地回环地址仅用于测试。可设置 DATA_DIR 和 PORT。
