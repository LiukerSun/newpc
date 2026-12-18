# Debian 部署

[返回项目首页](../README.md)

启动器固定访问 `https://downloads.example.invalid/newpc/`。Web 服务只监听本机，HTTPS 和路径前缀由反向代理处理。GitHub Releases 发布 Windows 客户端，服务端部署包在本地生成。

## 打包

先在 Windows 仓库根目录运行以下命令。

```powershell
.\test.cmd
node deploy/package.mjs
```

将 `NewPC-server.tar.gz` 传到服务器。包内包含启动器、后端、网页后台、默认清单和部署配置。打包脚本按文件清单收集内容，排除用户数据和环境变量文件。

另一个产物 `deploy.sh` 是面向全新主机的自解压脚本。它要求由 systemd 管理的原生 Nginx 或 OpenResty，使用 `newpc-example` 和端口 `18888`。已有服务、托管面板 容器、多个同名站点块请使用下面的手动步骤。

## 新装服务

以下示例使用 `newpc.service` 和 `127.0.0.1:8787`。先确认服务名、目录和端口未被占用。以 root 身份在部署包所在目录执行。

```sh
apt update
apt install -y nodejs openssl curl python3 ca-certificates
node -v  # 至少 18
mkdir -p /opt/newpc
tar --no-same-permissions -xzf NewPC-server.tar.gz -C /opt/newpc
install -m 644 /opt/newpc/newpc.service /etc/systemd/system/newpc.service
(umask 077; test -e /etc/newpc.env || printf 'ADMIN_PASSWORD=%s\n' "$(openssl rand -hex 24)" > /etc/newpc.env)
systemctl daemon-reload
systemctl enable --now newpc
curl -fsS http://127.0.0.1:8787/apps.json
```

在可信终端读取 `/etc/newpc.env` 中的初始密码。后台用户名为 `admin`。修改环境文件后重启服务。

| 环境变量 | 用途 |
| --- | --- |
| `PORT` | 监听端口，默认 8787 |
| `DATA_DIR` | 存放清单和安装包。示例服务使用 `/var/lib/newpc` |
| `ADMIN_PASSWORD` | 至少 16 位的后台密码 |
| `ADMIN_SCRYPT` | 已有的 scrypt 配置，格式为 32 位十六进制盐值、冒号、64 位十六进制摘要。设置后优先使用 |

## 配置反向代理

备份站点配置。将 [newpc.location.conf](newpc.location.conf) 合入域名对应的 HTTPS server 块，或使用 [Caddy 示例](Caddyfile.example)。确保 `/newpc/` 前缀在转发时被移除，保留 Nginx 的 `proxy_pass` 尾部斜杠。代理在容器内时，需要能访问宿主机回环地址。不要把服务端口直接暴露到公网。

检查代理配置并平滑重载。验证清单、后台登录和下载入口。

```sh
curl -fsS https://downloads.example.invalid/newpc/apps.json
curl -sS -o /dev/null -w '%{http_code}\n' https://downloads.example.invalid/newpc/admin  # 未登录应返回 401
curl -fsS https://downloads.example.invalid/newpc/NewPC.exe | sha256sum
```

## 升级已有部署

1. 用 `systemctl cat` 确认实际服务名、启动路径和环境文件。请沿用现有服务设置。
2. 备份服务文件、程序目录和数据目录。解压到暂存目录，核对文件后再更新程序目录。旧版根目录的 `server.mjs` 已移到 `server/server.mjs`，请同步更新 systemd 的 `ExecStart`。保留根目录的 `NewPC.exe` 下载路径。
3. 执行 `systemctl daemon-reload`，重启实际服务并完成上述验证。如有异常，恢复备份的程序目录和服务文件，再重载并重启。
4. 只更新启动器时，替换程序目录中的 `NewPC.exe` 即可。用部署前后的 SHA256 确认文件一致。

## 数据维护

后台首次搜索会用 Python 3 从微软下载 WinGet 索引，缓存到数据目录的 `winget.json`。超过 24 小时后首次查询会触发后台更新。更新失败时继续使用上次缓存，5 分钟后可重试。若首次下载失败，请检查服务器能否访问 `https://cdn.winget.microsoft.com/cache/source.msix` 及服务日志。手动添加软件不依赖索引。

首次启动时，服务将 `server/apps.json` 复制为数据目录中的 `apps.json`。之后通过后台发布清单。替换或移除软件不会自动删除旧文件。清理 `files/` 前先备份，并确认旧文件已无清单引用和进行中的下载。
## 自动同步 GitHub Release

升级现有站点时先备份。更新服务端文件（含 `server/releases.mjs`）和随包的 `NewPC.exe`，保留原数据目录。已有服务请勿重跑首次部署脚本。

1. 使用 Node.js 20+。为私有仓库 REPOSITORY_OWNER/newpc 创建只读 Contents 的细粒度令牌，仅在服务的 EnvironmentFile 中设置 `NEWPC_RELEASE_TOKEN`。首次部署脚本使用 `/etc/newpc-example.env`，标准模板使用 `/etc/newpc.env`。限制文件权限为 600，重启对应服务。不要把令牌写进客户端、仓库或网页。
2. 首页按钮改为 `href="/newpc/NewPC.exe" download="NewPC.exe"`。按代理模板将旧路径 `/NewPCSetup.exe` 转发到新版，若已有同名规则请替换。检查配置后重载代理。
3. 请求 `/newpc/release.json` 和 `/newpc/NewPC.exe`，核对 tag 及 SHA256。首次请求及距上次检查超过 60 秒的请求会查询 GitHub 最新正式版。下载通过校验后才替换缓存。失败时沿用已校验缓存，没有缓存则提供随包文件。未配置令牌时只提供随包文件，版本查询返回 503。
4. 3.5.0 起，图形启动器启动时检查版本和构建号，用户同意后用浏览器下载，需手动运行。旧启动器需先从网站更新一次。静默模式不检查。
