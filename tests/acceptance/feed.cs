using System;
using System.IO;
using System.Text;
using System.Threading;

// gesture.exe 자리에 넣는 가짜 보조 프로그램. 시험이 feed.lines에 덧붙인 줄을 그대로 stdout에 쓴다.
// 도는 폴더가 플러그인의 데이터 폴더라서, 파일이 바뀌어도 Tern이 플러그인을 다시 불러오지 않는다.
static class Feed
{
    static void Main()
    {
        var closed = new Thread(() => { Console.In.ReadToEnd(); Environment.Exit(0); });
        closed.IsBackground = true;
        closed.Start();
        using (var file = new FileStream("feed.lines", FileMode.Create, FileAccess.Read | FileAccess.Write, FileShare.ReadWrite))
        using (var output = Console.OpenStandardOutput())
        {
            var buffer = new byte[65536];
            while (true)
            {
                int count = file.Read(buffer, 0, buffer.Length);
                output.Write(buffer, 0, count);
                output.Flush();
                if (count == 0) Thread.Sleep(5);
            }
        }
    }
}
