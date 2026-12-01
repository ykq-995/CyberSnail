using System;
using System.Drawing;
using System.Drawing.Drawing2D;

internal sealed class CometTrail
{
    private enum SparkKind { Dust, Streak, Star }

    private struct Spark
    {
        internal float X, Y, DriftX, DriftY;
        internal float DirectionX, DirectionY, Birth, Lifetime, Size, Heat;
        internal SparkKind Kind;
    }

    private readonly Spark[] sparks = new Spark[448];
    private readonly PointF[] star = new PointF[8];
    private readonly PointF[] flare = new PointF[6];
    private readonly Random random = new Random();
    private int count;
    private int next;
    private bool sampled;
    private PointF tail;
    private float tailTime;
    private float directionX, directionY;
    private float intensity;

    internal void Reset()
    {
        count = next = 0;
        sampled = false;
        intensity = 0;
    }

    internal void Advance(PointF position, float time, float scale, bool continuous)
    {
        float dx = position.X - tail.X, dy = position.Y - tail.Y;
        float distance = (float)Math.Sqrt(dx * dx + dy * dy);
        float lapse = time - tailTime;
        if (sampled && continuous && lapse > 0 && lapse < .15f && distance >= 1)
        {
            directionX = dx / distance;
            directionY = dy / distance;
            intensity = Clamp((distance / lapse - 55) / (350 * scale));
            int steps = Math.Min(24, Math.Max(1, (int)Math.Ceiling(distance / (6 * scale))));
            for (int step = 1; step <= steps; step++)
            {
                float progress = (step - .65f + Unit() * .55f) / steps;
                var center = new PointF(tail.X + dx * progress, tail.Y + dy * progress);
                float born = tailTime + lapse * progress;
                Emit(center, born, scale, SparkKind.Streak);
                Emit(center, born, scale, SparkKind.Dust);
                Emit(center, born, scale, SparkKind.Dust);
                if (Unit() < .21f) Emit(center, born, scale, SparkKind.Star);
            }
        }
        else intensity = 0;
        sampled = true;
        tail = position;
        tailTime = time;
    }

    private void Emit(PointF center, float born, float scale, SparkKind kind)
    {
        // The wake widens as dust drifts away, while the hotter sparks stay close to its taper.
        float spread = Signed() * (kind == SparkKind.Streak ? 4.8f : 13.5f) * scale;
        float outward = (spread * 6 + Signed() * 40) * scale;
        float back = (26 + Unit() * 130) * scale;
        float lifetime = kind == SparkKind.Dust ? .17f + Unit() * .33f : .16f + Unit() * .20f;
        float size = kind == SparkKind.Star ? 3.0f + Unit() * 3.3f
            : kind == SparkKind.Streak ? 5 + Unit() * 13 : .65f + Unit() * 1.3f;
        sparks[next] = new Spark
        {
            X = center.X - directionY * spread,
            Y = center.Y + directionX * spread,
            DriftX = -directionX * back - directionY * outward,
            DriftY = -directionY * back + directionX * outward,
            DirectionX = directionX,
            DirectionY = directionY,
            Birth = born,
            Lifetime = lifetime,
            Size = size * scale,
            Heat = .42f + Unit() * .58f,
            Kind = kind
        };
        next = (next + 1) % sparks.Length;
        if (count < sparks.Length) count++;
    }

    internal void Paint(Graphics graphics, Point origin, int width, int height, float time, float scale, float opacity)
    {
        if (opacity <= 0 || count == 0) return;
        using (var brush = new SolidBrush(Color.Gold))
        using (var pen = new Pen(Color.Gold) { StartCap = LineCap.Round, EndCap = LineCap.Round })
        {
            PaintTailTip(graphics, brush, pen, origin, scale, opacity * intensity);
            for (int offset = 0; offset < count; offset++)
            {
                int index = (next - count + offset + sparks.Length) % sparks.Length;
                Spark particle = sparks[index];
                float seconds = time - particle.Birth;
                if (seconds < 0 || seconds >= particle.Lifetime) continue;
                float x = particle.X + particle.DriftX * seconds - origin.X;
                float y = particle.Y + particle.DriftY * seconds - origin.Y;
                float edge = Math.Min(Math.Min(x, width - x), Math.Min(y, height - y));
                if (edge <= 6) continue;
                float age = seconds / particle.Lifetime;
                float life = 1 - age;
                float fade = life * life * opacity * Clamp((edge - 6) / (36 * scale));
                float heat = particle.Heat * (1 - .68f * age);
                int alpha = (int)(fade * (particle.Kind == SparkKind.Dust ? 198 : 252));
                if (alpha < 5) continue;
                Color light = Color.FromArgb(alpha, 255, (int)(157 + heat * 94), (int)(31 + heat * 193));

                if (particle.Kind == SparkKind.Streak)
                {
                    float length = particle.Size * (.65f + .65f * age);
                    float backX = x - particle.DirectionX * length;
                    float backY = y - particle.DirectionY * length;
                    if (fade > .4f)
                    {
                        pen.Color = Color.FromArgb((int)(41 * fade), 255, 153, 21);
                        pen.Width = (3.3f + heat) * scale;
                        graphics.DrawLine(pen, backX, backY, x, y);
                    }
                    pen.Color = light;
                    pen.Width = (.68f + .66f * heat) * scale;
                    graphics.DrawLine(pen, backX, backY, x, y);
                }
                else if (particle.Kind == SparkKind.Star)
                {
                    brush.Color = Color.FromArgb(alpha / 5, 255, 173, 43);
                    Dot(graphics, brush, x, y, particle.Size * 1.42f);
                    brush.Color = light;
                    DrawStar(graphics, brush, x, y, particle.Size * (.65f + .35f * life));
                }
                else
                {
                    brush.Color = light;
                    Dot(graphics, brush, x, y, particle.Size * (.55f + .45f * life));
                }
            }
        }
    }

    private void PaintTailTip(Graphics graphics, SolidBrush brush, Pen pen, Point origin, float scale, float opacity)
    {
        if (opacity < .03f) return;
        float x = tail.X - origin.X, y = tail.Y - origin.Y;
        flare[0] = Along(x, y, -2, 0, scale);
        flare[1] = Along(x, y, 16, -7, scale);
        flare[2] = Along(x, y, 43, -4, scale);
        flare[3] = Along(x, y, 67, 0, scale);
        flare[4] = Along(x, y, 43, 5, scale);
        flare[5] = Along(x, y, 16, 8, scale);
        using (var glow = new LinearGradientBrush(flare[0], flare[3],
            Color.FromArgb((int)(124 * opacity), 255, 155, 22), Color.FromArgb(0, 255, 136, 15)))
            graphics.FillPolygon(glow, flare);
        float backX = x - directionX * 19 * scale, backY = y - directionY * 19 * scale;
        pen.Color = Color.FromArgb((int)(195 * opacity), 255, 212, 93);
        pen.Width = 2.0f * scale;
        graphics.DrawLine(pen, backX, backY, x, y);
        brush.Color = Color.FromArgb((int)(248 * opacity), 255, 240, 166);
        Dot(graphics, brush, x, y, 2.8f * scale);
    }

    private PointF Along(float x, float y, float back, float side, float scale)
    {
        return new PointF(x - (directionX * back + directionY * side) * scale,
            y + (directionX * side - directionY * back) * scale);
    }

    private static void Dot(Graphics graphics, SolidBrush brush, float x, float y, float radius)
    {
        graphics.FillEllipse(brush, x - radius, y - radius, 2 * radius, 2 * radius);
    }

    private void DrawStar(Graphics graphics, SolidBrush brush, float x, float y, float radius)
    {
        float inner = radius * .22f;
        star[0] = new PointF(x, y - radius);
        star[1] = new PointF(x + inner, y - inner);
        star[2] = new PointF(x + radius, y);
        star[3] = new PointF(x + inner, y + inner);
        star[4] = new PointF(x, y + radius);
        star[5] = new PointF(x - inner, y + inner);
        star[6] = new PointF(x - radius, y);
        star[7] = new PointF(x - inner, y - inner);
        graphics.FillPolygon(brush, star);
    }

    private float Unit() { return (float)random.NextDouble(); }
    private float Signed() { return 2 * Unit() - 1; }
    private static float Clamp(float value) { return Math.Max(0, Math.Min(1, value)); }
}
