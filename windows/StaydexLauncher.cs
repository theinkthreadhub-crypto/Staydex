using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

internal static class StaydexLauncher
{
    [STAThread]
    private static int Main(string[] args)
    {
        string mode = args.Length == 1 && (args[0] == "-Lan" || args[0] == "-Stop")
            ? " " + args[0]
            : "";
        string script = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Start-Staydex.ps1");
        string powershell = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");

        try
        {
            using (Process process = Process.Start(new ProcessStartInfo
            {
                FileName = powershell,
                Arguments = "-NoProfile -ExecutionPolicy RemoteSigned -File \"" + script + "\"" + mode,
                UseShellExecute = false,
                CreateNoWindow = true
            }))
            {
                return process == null ? 1 : 0;
            }
        }
        catch (Exception error)
        {
            MessageBox.Show(error.Message, "Staydex", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
