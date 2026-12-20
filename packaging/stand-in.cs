// Stands in for the window and the engine in test.mjs. Holds the same lock as the real one, until its file is gone.
using System; using System.IO; using System.Reflection; using System.Threading;
[assembly: AssemblyFileVersion("0.0.0.0")]
static class StandIn {
  static int Main(string[] args) {
    // Like the engine: it stops when `idle` exists, which stands for "no agent works". Otherwise it says why not.
    if (args.Length == 1 && args[0] == "--stop") {
      string at = Environment.GetEnvironmentVariable("SAVRION_DATA");
      if (!File.Exists(Path.Combine(at, "idle"))) { Console.Write("\u201cfix it\u201d is still working."); return 1; }
      File.WriteAllText(Path.Combine(at, "stopped"), "");
      return 0;
    }
    // What was moved aside before a delete. `stuck` stands for a file that another program has open.
    if (args.Length == 1 && args[0].StartsWith("--held")) {
      string aside = Path.Combine(Environment.GetEnvironmentVariable("SAVRION_DATA"), "aside");
      if (args[0] == "--held") { Console.Write("1 thing, 4 KB"); return 0; }
      if (File.Exists(Path.Combine(aside, "stuck"))) return 1;
      Directory.Delete(aside, true); return 0;
    }
    // The line that starts Savrion with Windows goes. In a test that is a file.
    if (args.Length == 1 && args[0] == "--uninstall") {
      // An inherited test position would make startup::kept skip the real startup entry.
      if (Environment.GetEnvironmentVariable("SAVRION_POS") != null) return 7;
      File.Delete(Path.Combine(Environment.GetEnvironmentVariable("SAVRION_DATA"), "startup.txt")); return 0;
    }
    // Setup starts Savrion again.
    if (args.Length > 0 && args[0] == "--fake") {
      File.WriteAllText(Path.Combine(Environment.GetEnvironmentVariable("SAVRION_DATA"), "began"), string.Join(" ", args)); return 0;
    }
    // Holds a file so that nobody else can change it, until `busy` is gone.
    if (args[0] == "--hold") {
      using (File.Open(args[1], FileMode.Open, FileAccess.Read, FileShare.None)) {
        File.WriteAllText(args[2], ""); while (File.Exists(args[2])) Thread.Sleep(50);
      }
      return 0;
    }
    string data = args[0], name = args[1], busy = args[2];
    using (var f = new FileStream(Path.Combine(data, name + ".lock"), FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete)) {
      try { f.Lock(0, long.MaxValue); } catch (IOException) { return 9; }
      while (File.Exists(busy) && !File.Exists(Path.Combine(data, "stopped"))) Thread.Sleep(50);
      f.Unlock(0, long.MaxValue);
    }
    File.Delete(Path.Combine(data, "stopped"));
    return 0;
  }
}
