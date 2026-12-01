using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

internal sealed class EyeMotion : IDisposable
{
    internal const int Padding = 10;
    internal const double Duration = 1.65;
    private const int PatchWidth = 220;
    private const int PatchHeight = 210;
    private const int Stride = PatchWidth * 4;
    private static readonly int[] Rows = { 64, 70, 78, 88, 98, 120, 140, 160, 186 };
    private static readonly int[] Division = { 163, 108, 100, 86, 57, 51, 39, 34, 41 };
    private static readonly int[] ShellEdge = { 205, 205, 205, 205, 204, 153, 131, 122, 108 };
    private readonly byte[] neutral = new byte[Stride * PatchHeight];
    private readonly byte[] eyes = new byte[Stride * PatchHeight];
    private readonly byte[] frame = new byte[Stride * PatchHeight];
    private readonly float[] leftWeight = new float[PatchHeight * PatchWidth];
    private readonly float[] rightWeight = new float[PatchHeight * PatchWidth];
    internal Bitmap Image { get; private set; }

    internal EyeMotion(Bitmap source)
    {
        // The spare transparent space lets the tips of the eyelashes travel outside the resting bounds.
        Image = new Bitmap(source.Width + 2 * Padding, source.Height + 2 * Padding, PixelFormat.Format32bppPArgb);
        using (Graphics g = Graphics.FromImage(Image))
        {
            g.CompositingMode = CompositingMode.SourceCopy;
            g.DrawImageUnscaled(source, Padding, Padding);
        }
        MapPatch(neutral, false);
        for (int y = 0; y < PatchHeight; y++)
        {
            float localY = y - Padding;
            float split = Interpolate(localY, Division);
            float shell = Interpolate(localY, ShellEdge);
            float leftHeight = 1 - Ease((localY - 83) / 104);
            float rightHeight = 1 - Ease((localY - 125) / 63);
            for (int x = 0; x < PatchWidth; x++)
            {
                float localX = x - Padding;
                float leftMix = 1 - Ease((localX - split + 10) / 20);
                float protection = 1 - Ease((localX - shell + 15) / 15);
                int index = y * PatchWidth + x;
                leftWeight[index] = leftHeight * leftMix * protection;
                rightWeight[index] = rightHeight * (1 - leftMix) * protection;
            }
        }
    }

    internal void Render(double seconds)
    {
        double t = Math.Max(0, Math.Min(Duration, seconds));
        double envelope = Math.Sin(t / Duration * Math.PI);
        float leftX = (float)(7.7 * envelope * Math.Sin(t * 4.35));
        float rightX = (float)(9.1 * envelope * Math.Sin(t * 4.35 - .65));
        float leftY = (float)(3.8 * envelope * Math.Sin(t * 5.2 + 1.8));
        float rightY = (float)(4.5 * envelope * Math.Sin(t * 5.2 + 1.1));
        float glance = (float)(2.8 * envelope * Math.Sin(t * 4.6 + .5));
        Buffer.BlockCopy(neutral, 0, eyes, 0, neutral.Length);
        ShadeEye(63.7f, 61.0f, 41.0f, 39.1f, Blink(t - .54), glance);
        ShadeEye(117.7f, 107.8f, 33.4f, 31.5f, Blink(t - .58), glance);
        for (int y = 0; y < PatchHeight; y++)
        {
            for (int x = 0; x < PatchWidth; x++)
            {
                int index = y * PatchWidth + x;
                float l = leftWeight[index], r = rightWeight[index];
                if (l + r < .001f)
                {
                    int p = index * 4;
                    frame[p] = eyes[p]; frame[p + 1] = eyes[p + 1];
                    frame[p + 2] = eyes[p + 2]; frame[p + 3] = eyes[p + 3];
                }
                else Sample(eyes, x - l * leftX - r * rightX, y - l * leftY - r * rightY, frame, index * 4);
            }
        }
        MapPatch(frame, true);
    }

    private void ShadeEye(float cx, float cy, float rx, float ry, float closure, float glance)
    {
        if (closure == 0 && Math.Abs(glance) < .02f) return;
        cx += Padding;
        cy += Padding;
        for (int y = (int)(cy - ry); y <= cy + ry; y++)
        {
            float v = (y - cy) / ry;
            for (int x = (int)(cx - rx); x <= cx + rx; x++)
            {
                float u = (x - cx) / rx;
                float radiusSquared = u * u + v * v;
                if (radiusSquared >= 1) continue;
                int p = (y * PatchWidth + x) * 4;
                int alpha = neutral[p + 3];
                if (alpha < 190) continue;
                float edge = (float)Math.Sqrt(1 - u * u);
                float gazeWeight = Ease((1 - radiusSquared) * 2.4f);
                Sample(neutral, x - glance * gazeWeight, y - glance * gazeWeight * .23f, eyes, p);
                // The top lid closes over most of the oval; the lower lid rises a little to meet it.
                float seam = edge * (.13f + .15f * (1 - u * u));
                float topLimit = -edge + (seam + edge) * closure;
                float bottomLimit = edge + (seam - edge) * closure;
                float cover = Math.Max(topLimit - v, v - bottomLimit) * ry;
                if (closure <= 0 || cover < -.6f) continue;
                float boundary = Ease((1 - radiusSquared) * Math.Min(rx, ry) * .73f);
                float shut = Ease((closure - .96f) / .04f);
                float amount = Math.Max(Ease(cover + .63f), shut) * boundary * Ease(closure * 7);
                float light = Ease((1 - radiusSquared) * 1.38f) * (1 - (u + 1) * .20f);
                float crease = Ease((1.7f - Math.Abs(v - seam) * ry) / 1.5f) * Ease((closure - .81f) / .19f);
                float skinB = 61 + 73 * light;
                float skinG = 38 + 57 * light;
                float skinR = 25 + 54 * light;
                Blend(p, 0, skinB + (37 - skinB) * crease, amount, alpha);
                Blend(p, 1, skinG + (17 - skinG) * crease, amount, alpha);
                Blend(p, 2, skinR + (13 - skinR) * crease, amount, alpha);
                eyes[p + 3] = (byte)alpha;
            }
        }
    }

    private void Blend(int p, int channel, float value, float amount, int alpha)
    {
        int index = p + channel;
        eyes[index] = (byte)(eyes[index] + (value * alpha / 255 - eyes[index]) * amount + .5f);
    }

    private static void Sample(byte[] source, float x, float y, byte[] target, int destination)
    {
        if (x < 0 || y < 0 || x >= PatchWidth - 1 || y >= PatchHeight - 1)
        {
            target[destination] = target[destination + 1] = target[destination + 2] = target[destination + 3] = 0;
            return;
        }
        int x0 = (int)x, y0 = (int)y;
        float fx = x - x0, fy = y - y0;
        int sourceOffset = y0 * Stride + x0 * 4;
        for (int c = 0; c < 4; c++)
        {
            int p = sourceOffset + c;
            float top = source[p] + (source[p + 4] - source[p]) * fx;
            float bottom = source[p + Stride] + (source[p + Stride + 4] - source[p + Stride]) * fx;
            target[destination + c] = (byte)(top + (bottom - top) * fy + .5f);
        }
    }

    private void MapPatch(byte[] pixels, bool write)
    {
        BitmapData data = Image.LockBits(new Rectangle(0, 0, PatchWidth, PatchHeight),
            write ? ImageLockMode.WriteOnly : ImageLockMode.ReadOnly, PixelFormat.Format32bppPArgb);
        try
        {
            for (int y = 0; y < PatchHeight; y++)
            {
                IntPtr address = IntPtr.Add(data.Scan0, y * data.Stride);
                if (write) Marshal.Copy(pixels, y * Stride, address, Stride);
                else Marshal.Copy(address, pixels, y * Stride, Stride);
            }
        }
        finally { Image.UnlockBits(data); }
    }

    private static float Blink(double seconds)
    {
        if (seconds <= 0 || seconds >= .32) return 0;
        if (seconds <= .08) return Ease((float)(seconds / .08));
        if (seconds <= .16) return 1;
        return Ease((float)((.32 - seconds) / .16));
    }

    private static float Interpolate(float y, int[] values)
    {
        if (y <= Rows[0]) return values[0];
        for (int i = 1; i < Rows.Length; i++)
        {
            if (y <= Rows[i])
                return values[i - 1] + (values[i] - values[i - 1]) * (y - Rows[i - 1]) / (Rows[i] - Rows[i - 1]);
        }
        return values[values.Length - 1];
    }

    private static float Ease(float value)
    {
        value = Math.Max(0, Math.Min(1, value));
        return value * value * (3 - 2 * value);
    }

    public void Dispose() { Image.Dispose(); }
}
