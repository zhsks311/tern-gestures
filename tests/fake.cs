using System;
using System.IO;

static class Fake
{
    static void Main()
    {
        Console.Write(File.ReadAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, @"tests\strokes.lines")));
        Console.In.ReadToEnd();
    }
}
