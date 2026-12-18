using System;
using System.IO;
using System.Text;

public static class EntropiaE2eClaudeStub
{
    public static int Main(string[] args)
    {
        string path = Environment.GetEnvironmentVariable("ENTROPIA_E2E_CLI_LOG");
        if (String.IsNullOrEmpty(path)) return 2;
        File.AppendAllText(path, String.Join("\t", args) + Environment.NewLine, new UTF8Encoding(false));
        return 0;
    }
}
