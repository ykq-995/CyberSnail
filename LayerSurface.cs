using System;
using System.ComponentModel;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

internal sealed class LayerSurface : IDisposable
{
    private readonly int width;
    private readonly int height;
    private IntPtr memory;
    private IntPtr bitmapHandle;
    private IntPtr previous;
    internal Bitmap Bitmap { get; private set; }

    internal LayerSurface(int width, int height)
    {
        this.width = width;
        this.height = height;
        try
        {
            memory = CreateCompatibleDC(IntPtr.Zero);
            if (memory == IntPtr.Zero) throw new Win32Exception();
            var info = new BitmapInfo {
                Size = (uint)Marshal.SizeOf(typeof(BitmapInfo)), Width = width, Height = -height,
                Planes = 1, BitCount = 32
            };
            IntPtr pixels;
            bitmapHandle = CreateDIBSection(memory, ref info, 0, out pixels, IntPtr.Zero, 0);
            if (bitmapHandle == IntPtr.Zero) throw new Win32Exception();
            previous = SelectObject(memory, bitmapHandle);
            if (previous == IntPtr.Zero || previous == new IntPtr(-1)) throw new Win32Exception();
            Bitmap = new Bitmap(width, height, width * 4, PixelFormat.Format32bppPArgb, pixels);
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    internal void Present(IntPtr window, int x, int y)
    {
        var destination = new NativePoint { X = x, Y = y };
        var source = new NativePoint();
        var size = new NativePoint { X = width, Y = height };
        var blend = new Blend { ConstantAlpha = 255, AlphaFormat = 1 };
        if (!UpdateLayeredWindow(window, IntPtr.Zero, ref destination, ref size, memory, ref source, 0, ref blend, 2))
            throw new Win32Exception();
    }

    public void Dispose()
    {
        if (Bitmap != null) { Bitmap.Dispose(); Bitmap = null; }
        if (memory != IntPtr.Zero && previous != IntPtr.Zero && previous != new IntPtr(-1))
            SelectObject(memory, previous);
        if (bitmapHandle != IntPtr.Zero) { DeleteObject(bitmapHandle); bitmapHandle = IntPtr.Zero; }
        if (memory != IntPtr.Zero) { DeleteDC(memory); memory = IntPtr.Zero; }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint { internal int X, Y; }
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    private struct Blend { internal byte Operation, Flags, ConstantAlpha, AlphaFormat; }
    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfo
    {
        internal uint Size;
        internal int Width, Height;
        internal ushort Planes, BitCount;
        internal uint Compression, ImageSize;
        internal int XPelsPerMeter, YPelsPerMeter;
        internal uint ColorsUsed, ColorsImportant;
    }

    [DllImport("gdi32.dll", SetLastError = true)]
    private static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll", SetLastError = true)]
    private static extern IntPtr CreateDIBSection(IntPtr dc, ref BitmapInfo info, uint usage, out IntPtr pixels, IntPtr section, uint offset);
    [DllImport("gdi32.dll", SetLastError = true)]
    private static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")]
    private static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")]
    private static extern bool DeleteDC(IntPtr dc);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool UpdateLayeredWindow(IntPtr window, IntPtr destinationDc, ref NativePoint destination,
        ref NativePoint size, IntPtr sourceDc, ref NativePoint source, uint key, ref Blend blend, uint flags);
}
