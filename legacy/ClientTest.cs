using System;
using System.IO;
using System.Net;
using System.Text;
using System.Reflection;
using System.Windows.Forms;
class ClientTest {
    [STAThread]
    static void Main(){
        var type=typeof(NewPC);
        using(var f=(Form)Activator.CreateInstance(type,true)){
            var method=type.GetMethod("Sync",BindingFlags.NonPublic|BindingFlags.Instance);
            ((System.Threading.Tasks.Task)method.Invoke(f,null)).Wait();
            foreach(Control c in f.Controls)
                if(c is DataGridView && ((DataGridView)c).RowCount!=7) throw new Exception("Defaults");
        }
        var uri=new Uri("http://127.0.0.1:18987/");
        string json;
        using(var wc=new WebClient(){Encoding=Encoding.UTF8})
            json=wc.DownloadString(new Uri(uri,"apps.json"));
        var p=NewPC.Parse(json)[0];
        var path=NewPC.Download(p,uri,Console.WriteLine);
        if(File.ReadAllText(path)!="test fixture") throw new Exception("Bad fixture");
        File.Delete(path);
        Directory.Delete(Path.GetDirectoryName(path));
        p.sha256=new string('0',64);
        try {NewPC.Download(p,uri,Console.WriteLine);}
        catch(Exception ex){if(ex.Message.Contains("SHA256")){Console.WriteLine("Client tests passed");return;}throw;}
        throw new Exception("Hash mismatch accepted");
    }
}
