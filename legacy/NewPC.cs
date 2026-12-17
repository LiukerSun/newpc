using System;
using System.Collections.Generic;
using System.Linq;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;
using System.Net;
using System.Security.Cryptography;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;
using System.Threading.Tasks;
using System.Text.RegularExpressions;

public class Package {
    public string name {get;set;}
    public string id {get;set;}
    public string url {get;set;}
    public bool selected {get;set;}
    public string file {get;set;}
    public string sha256 {get;set;}
}

class NewPC : Form {
    static bool SafeUrl(string value) {
        Uri u;
        return Uri.TryCreate(value,UriKind.Absolute,out u) && u.UserInfo=="" &&
            (u.Scheme=="https" || (u.Scheme=="http" && u.IsLoopback));
    }
    internal static List<Package> Parse(string raw) {
        var list=new JavaScriptSerializer().Deserialize<List<Package>>(raw);
        if(list==null || list.Count>200) throw new Exception("清单格式错误或超过 200 项");
        foreach(var p in list) {
            if(string.IsNullOrWhiteSpace(p.name) || p.name.Length>64 ||
               !Regex.IsMatch(p.id??"", @"\A[A-Za-z0-9][A-Za-z0-9._+-]{0,127}\z") ||
               (!string.IsNullOrEmpty(p.url) && !SafeUrl(p.url)))
                throw new Exception("软件名称、ID 或官网地址无效");
            if(!string.IsNullOrEmpty(p.file) &&
                (!Regex.IsMatch(p.file,@"\A[a-zA-Z0-9][a-zA-Z0-9._-]*\.(exe|msi)\z",RegexOptions.IgnoreCase) ||
                 !Regex.IsMatch(p.sha256??"", @"\A[0-9a-fA-F]{64}\z")))
                throw new Exception("安装包文件名或校验值错误");
        }
        if(list.Select(p=>p.id).Distinct(StringComparer.OrdinalIgnoreCase).Count()!=list.Count)
            throw new Exception("软件 ID 重复");
        return list;
    }

    static string Hash(string path) {
        using(var stream=File.OpenRead(path))
        using(var sha=SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","").ToLowerInvariant();
    }
    static string Bundled() {
        using(var reader=new StreamReader(typeof(NewPC).Assembly.GetManifestResourceStream("apps.json")))
            return reader.ReadToEnd();
    }
    static string WingetArgs(Package p) {
        return "install --exact --id "+p.id+" --source winget --silent --accept-source-agreements --accept-package-agreements --disable-interactivity";
    }
    internal static string Download(Package p,Uri source,Action<string> progress) {
        string dir=Path.Combine(Path.GetTempPath(),"NewPC-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        string path=Path.Combine(dir,p.file);
        try {
            var request=(HttpWebRequest)WebRequest.Create(new Uri(source,"files/"+p.file));
            request.AllowAutoRedirect=false;
            using(var response=(HttpWebResponse)request.GetResponse())
            using(var input=response.GetResponseStream())
            using(var output=File.Create(path)) {
                if(response.StatusCode!=HttpStatusCode.OK) throw new IOException("请使用服务器最终地址");
                byte[] buffer=new byte[81920];
                int n;
                long total=0,last=-1;
                while((n=input.Read(buffer,0,buffer.Length))>0) {
                    total+=n;
                    if(total>2147483648L) throw new IOException("安装包超过 2 GiB");
                    output.Write(buffer,0,n);
                    if(total/1048576!=last) {
                        last=total/1048576;
                        progress("已下载 "+last+" MiB");
                    }
                }
            }
            progress("校验 SHA256…");
            if(Hash(path)!=p.sha256.ToLowerInvariant()) throw new Exception("SHA256 不匹配，已阻止运行");
            return path;
        } catch {
            File.Delete(path);
            Directory.Delete(dir);
            throw;
        }
    }
    static string Install(Package p,Uri source,Action<string> progress) {
        if(string.IsNullOrEmpty(p.file)) {
            string exe=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),@"Microsoft\WindowsApps\winget.exe");
            if(!File.Exists(exe)) return "未找到 WinGet，请用官网";
            var info=new ProcessStartInfo(exe,WingetArgs(p)){UseShellExecute=false,CreateNoWindow=true};
            using(var proc=Process.Start(info)) {
                proc.WaitForExit();
                if(proc.ExitCode==0) return "安装成功";
                return "WinGet 0x"+proc.ExitCode.ToString("X8");
            }
        }
        string path=Download(p,source,progress);
        progress("正在运行安装程序…");
        bool msi=path.EndsWith(".msi",StringComparison.OrdinalIgnoreCase);
        var start=msi ? new ProcessStartInfo(Path.Combine(Environment.SystemDirectory,"msiexec.exe"),"/i \""+path+"\"") : new ProcessStartInfo(path);
        start.UseShellExecute=true;
        using(var proc=Process.Start(start)) {
            proc.WaitForExit();
            return proc.ExitCode==0 ? "安装程序已退出 (0)" : "退出码 "+proc.ExitCode;
        }
    }

    TextBox address=new TextBox();
    Label status=new Label();
    DataGridView grid=new DataGridView();
    Button refresh=new Button(), run=new Button(), all=new Button();
    Uri source;
    bool busy;
    string config=Path.Combine(Application.StartupPath,"server.txt");

    void Place(Control c,string label,int x,int y,int w,int h) {
        c.Text=label;
        c.SetBounds(x,y,w,h);
        Controls.Add(c);
        var b=c as Button;
        if(b!=null) {
            b.FlatStyle=FlatStyle.Flat;
            b.FlatAppearance.BorderSize=0;
            b.BackColor=Color.FromArgb(229,236,248);
            b.Cursor=Cursors.Hand;
        }
    }
    NewPC() {
        Font=new Font("Microsoft YaHei UI",10);
        Text="NewPC   /   出差装机";
        StartPosition=FormStartPosition.CenterScreen;
        BackColor=Color.FromArgb(246,248,252);
        ForeColor=Color.FromArgb(25,40,67);
        ClientSize=new Size(920,575);
        MinimumSize=Size;
        var title=new Label(){Font=new Font(Font.FontFamily,17,FontStyle.Bold)};
        Place(title,"NewPC   /   软件安装",24,18,480,40);
        Place(new Label(),"服务器",26,74,64,30);
        Place(address,"",96,71,675,32);
        Place(refresh,"同步清单",785,67,110,34);
        address.Anchor=AnchorStyles.Top|AnchorStyles.Left|AnchorStyles.Right;
        refresh.Anchor=AnchorStyles.Top|AnchorStyles.Right;
        Place(grid,"",25,120,870,365);
        grid.Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top|AnchorStyles.Bottom;
        grid.AllowUserToAddRows=grid.AllowUserToDeleteRows=grid.RowHeadersVisible=false;
        grid.BackgroundColor=Color.White;
        grid.BorderStyle=BorderStyle.None;
        grid.CellBorderStyle=DataGridViewCellBorderStyle.SingleHorizontal;
        grid.GridColor=BackColor;
        grid.RowTemplate.Height=43;
        grid.ColumnHeadersHeight=36;
        grid.AutoSizeColumnsMode=DataGridViewAutoSizeColumnsMode.Fill;
        grid.DefaultCellStyle.SelectionBackColor=Color.AliceBlue;
        grid.DefaultCellStyle.SelectionForeColor=ForeColor;
        grid.Columns.Add(new DataGridViewCheckBoxColumn(){HeaderText="选",FillWeight=30});
        grid.Columns.Add("name","软件");
        grid.Columns.Add("id","安装来源");
        grid.Columns.Add("result","状态");
        grid.Columns.Add(new DataGridViewLinkColumn(){HeaderText="手动",FillWeight=35});
        grid.Columns[2].FillWeight=145;
        grid.Columns[3].FillWeight=140;
        foreach(DataGridViewColumn c in grid.Columns) {
            c.ReadOnly=c.Index!=0;
            c.SortMode=DataGridViewColumnSortMode.NotSortable;
        }
        Place(all,"全选 / 清空",25,508,110,39);
        Place(status,"",150,505,570,59);
        Place(run,"安装所选",735,504,160,46);
        run.BackColor=Color.FromArgb(35,87,210);
        run.ForeColor=Color.White;
        run.Anchor=AnchorStyles.Bottom|AnchorStyles.Right;
        all.Anchor=status.Anchor=AnchorStyles.Bottom|AnchorStyles.Left;
        grid.CellContentClick+=(s,e)=>{
            if(e.RowIndex<0 || e.ColumnIndex!=4) return;
            var p=(Package)grid.Rows[e.RowIndex].Tag;
            if(!string.IsNullOrEmpty(p.url)) {
                try {Process.Start(p.url);} catch(Exception err){status.Text=err.Message;}
            }
        };
        all.Click+=(s,e)=>{
            grid.EndEdit();
            bool select=grid.Rows.Cast<DataGridViewRow>().Any(r=>!(bool)r.Cells[0].Value);
            foreach(DataGridViewRow r in grid.Rows) r.Cells[0].Value=select;
        };
        address.TextChanged+=(s,e)=>{run.Enabled=false;status.Text="地址已改变，请同步清单";};
        refresh.Click+=async(s,e)=>await Sync();
        run.Click+=async(s,e)=>await Batch();
        Shown+=async(s,e)=>{
            try {
                address.Text=File.Exists(config)?File.ReadAllText(config).Trim():"https://downloads.example.invalid/newpc";
                await Sync();
            } catch(Exception ex){status.Text=ex.Message;}
        };
        FormClosing+=(s,e)=>{if(busy){e.Cancel=true;status.Text="请等待当前操作结束";}};
    }
    void LockUI(bool value) {
        busy=value;
        address.Enabled=refresh.Enabled=all.Enabled=grid.Enabled=!value;
        run.Enabled=!value && grid.Rows.Count>0;
    }
    async Task Sync() {
        LockUI(true);
        grid.Rows.Clear();
        status.Text="正在读取软件清单…";
        try {
            string value=address.Text.Trim().TrimEnd('/');
            string raw=Bundled();
            source=null;
            if(value!="") {
                if(!SafeUrl(value) || value.Contains("?") || value.Contains("#")) throw new Exception("请填写 HTTPS 服务器根地址");
                source=new Uri(value+"/");
                using(var wc=new WebClient(){Encoding=Encoding.UTF8})
                    raw=await wc.DownloadStringTaskAsync(new Uri(source,"apps.json"));
            }
            var items=Parse(raw.TrimStart('\uFEFF'));
            foreach(var p in items) {
                int i=grid.Rows.Add(p.selected,p.name,string.IsNullOrEmpty(p.file)?p.id:p.file,"待安装",string.IsNullOrEmpty(p.url)?"":"官网");
                grid.Rows[i].Tag=p;
            }
            status.Text=(source==null?"内置 WinGet 清单":"服务器清单")+" · "+items.Count+" 项";
            if(value!="" || File.Exists(config)) File.WriteAllText(config,value);
        } catch(Exception ex){status.Text=ex.Message;}
        finally {LockUI(false);}
    }
    async Task Batch() {
        grid.EndEdit();
        var rows=grid.Rows.Cast<DataGridViewRow>().Where(r=>(bool)r.Cells[0].Value).ToList();
        if(rows.Count==0){status.Text="请勾选软件";return;}
        var names=rows.Select(r=>((Package)r.Tag).name).ToArray();
        string msg="将从 "+(source==null?"WinGet":source.AbsoluteUri+" 或 WinGet")+" 安装 "+rows.Count+" 项。\n"+
            string.Join("、",names.Take(12))+(names.Length>12?"…":"")+
            "\n\n服务器安装包将在校验后运行。WinGet 会自动接受软件和源协议。确认信任来源并继续吗？";
        if(MessageBox.Show(msg,"确认安装",MessageBoxButtons.OKCancel,MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)!=DialogResult.OK)return;
        LockUI(true);
        int i=0;
        try {
            foreach(var row in rows) {
                var p=(Package)row.Tag;
                status.Text=(++i)+" / "+rows.Count+"    "+p.name;
                row.Cells[3].Value="下载或安装中…";
                grid.FirstDisplayedScrollingRowIndex=row.Index;
                Action<string> report=message=>BeginInvoke(new Action(()=>row.Cells[3].Value=message));
                try {row.Cells[3].Value=await Task.Run(()=>Install(p,source,report));}
                catch(Exception ex){row.Cells[3].Value=ex.Message;}
            }
            status.Text="已处理 "+i+" 项，请查看每项结果";
        } finally {LockUI(false);}
    }
    [STAThread]
    static void Main(string[] args) {
        ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new NewPC());
    }
}
