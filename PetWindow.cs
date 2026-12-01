using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

internal sealed class PetWindow : Form
{
    private enum Phase { Idle, Enter, Leave, Swallow, Burst }
    private const int AnimationCanvas = 488;
    private const int OrbitCanvas = 600;
    private const double OrbitSeconds = 1.82;
    private readonly Bitmap sprite;
    private readonly Stopwatch clock = new Stopwatch();
    private readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 33 };
    private readonly System.Windows.Forms.Timer eyeDelay = new System.Windows.Forms.Timer();
    private readonly Random random = new Random();
    private readonly CometTrail comet = new CometTrail();
    private readonly Action onPark;
    private readonly Action<Recycle.Result> onRecycle;
    private Phase phase;
    private LayerSurface surface;
    private EyeMotion eyeMotion;
    private Rectangle area;
    private RectangleF spriteRect;
    private PointF anchor;
    private PointF world;
    private PointF dropOrigin;
    private Point canvasOrigin;
    private Point dragStart;
    private PointF dragAnchor;
    private bool dragging;
    private bool shellHover;
    private bool fileOver;
    private bool mirror;
    private bool busy;
    private bool busyFinished;
    private bool eyesPlaying;
    private bool parkedOnce;
    private Recycle.Result recycleResult;
    private int petWidth;
    private int petHeight;

    internal bool Ready { get { return phase == Phase.Idle && !busy; } }

    internal PetWindow(Action onPark, Action<Recycle.Result> onRecycle)
    {
        this.onPark = onPark;
        this.onRecycle = onRecycle;
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("Pet.png"))
        using (var decoded = Image.FromStream(stream))
            sprite = new Bitmap(decoded);
        FormBorderStyle = FormBorderStyle.None;
        Text = "赛博小蜗";
        ShowInTaskbar = false;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        AllowDrop = true;
        timer.Tick += Tick;
        eyeDelay.Tick += StartEyes;
        SetStyle(ControlStyles.StandardClick | ControlStyles.StandardDoubleClick, true);
    }

    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams
    {
        get
        {
            var parameters = base.CreateParams;
            parameters.ExStyle |= 0x00080000 | 0x08000000 | 0x00000080; // Layered, no activate, tool window.
            return parameters;
        }
    }

    protected override void WndProc(ref Message message)
    {
        if (message.Msg == 0x21)
        {
            message.Result = new IntPtr(3); // MA_NOACTIVATE
            return;
        }
        base.WndProc(ref message);
    }

    internal void Appear(bool animate)
    {
        if (Visible) return;
        area = Screen.FromPoint(Cursor.Position).WorkingArea;
        petWidth = Math.Max(132, Math.Min(220, (int)(area.Height * .19)));
        petHeight = petWidth * sprite.Height / sprite.Width;
        if (!parkedOnce || !area.Contains(Point.Round(anchor)))
        {
            anchor = new PointF(area.Right - petWidth / 2f - 36, area.Bottom - petHeight / 2f - 32);
            parkedOnce = true;
        }
        world = anchor;
        mirror = false;
        phase = animate ? Phase.Enter : Phase.Idle;
        comet.Reset();
        DrawFrame(0);
        Show();
        DrawFrame(0);
        if (animate)
        {
            SetClickThrough(true);
            StartTimer();
        }
        else ScheduleEyes();
    }

    internal void Depart()
    {
        if (!Ready || !Visible) return;
        PauseEyes();
        area = Screen.FromPoint(Point.Round(anchor)).WorkingArea;
        comet.Reset();
        fileOver = shellHover = false;
        phase = Phase.Leave;
        SetClickThrough(true);
        StartTimer();
    }

    internal void Feed(string[] files, Point? screenPoint)
    {
        if (!Ready || files == null || files.Length == 0) return;
        if (!Visible) Appear(false);
        PauseEyes();
        busy = true;
        busyFinished = false;
        recycleResult = null;
        fileOver = shellHover = false;
        phase = Phase.Swallow;
        dropOrigin = screenPoint.HasValue
            ? new PointF(screenPoint.Value.X, screenPoint.Value.Y)
            : new PointF(anchor.X + petWidth * .48f, anchor.Y - petHeight * .40f);
        StartTimer();
        var worker = new Thread(delegate()
        {
            Recycle.Result result;
            try { result = Recycle.Send(files); }
            catch (Exception error)
            {
                result = new Recycle.Result();
                result.Failed.Add(error.Message);
            }
            try { BeginInvoke((Action)(() => Recycled(result))); }
            catch (InvalidOperationException) { }
        });
        worker.IsBackground = true;
        worker.SetApartmentState(ApartmentState.STA);
        worker.Start();
    }

    private void Recycled(Recycle.Result result)
    {
        recycleResult = result;
        busyFinished = true;
        if (!timer.Enabled) FinishSwallow();
    }

    private void FinishSwallow()
    {
        if (recycleResult.Succeeded > 0)
        {
            phase = Phase.Burst;
            StartTimer();
        }
        else FinishFeed();
    }

    private void FinishFeed()
    {
        phase = Phase.Idle;
        busy = false;
        timer.Stop();
        DrawFrame(0);
        ScheduleEyes();
        onRecycle(recycleResult);
        onPark();
    }

    private void StartTimer()
    {
        clock.Restart();
        timer.Start();
    }

    private void ScheduleEyes()
    {
        if (!Visible) return;
        eyeDelay.Interval = random.Next(3800, 7201);
        eyeDelay.Start();
    }

    private void StartEyes(object sender, EventArgs args)
    {
        eyeDelay.Stop();
        if (!Visible || !Ready) return;
        if (dragging || fileOver) { ScheduleEyes(); return; }
        if (eyeMotion == null) eyeMotion = new EyeMotion(sprite);
        eyesPlaying = true;
        StartTimer();
    }

    private void PauseEyes()
    {
        eyeDelay.Stop();
        if (!eyesPlaying) return;
        eyesPlaying = false;
        timer.Stop();
    }

    private void Tick(object sender, EventArgs args)
    {
        double elapsed = clock.Elapsed.TotalSeconds;
        if (phase == Phase.Idle && eyesPlaying)
        {
            if (elapsed < EyeMotion.Duration) eyeMotion.Render(elapsed);
            else
            {
                PauseEyes();
                ScheduleEyes();
            }
            DrawFrame(0);
        }
        else if (phase == Phase.Enter || phase == Phase.Leave)
        {
            double progress = Math.Min(1, elapsed / OrbitSeconds);
            PointF next = Orbit(progress);
            float dx = next.X - world.X;
            bool previousFacing = mirror;
            if (dx > 7) mirror = true;
            else if (dx < -7) mirror = false;
            world = next;
            float tailX = world.X + petWidth * (mirror ? -.475f : .475f);
            comet.Advance(new PointF(tailX, world.Y + petHeight * .345f), (float)elapsed,
                petWidth / 200f, mirror == previousFacing);
            if (progress < 1) DrawFrame(progress);
            else FinishOrbit();
        }
        else if (phase == Phase.Swallow)
        {
            if (elapsed < .36) DrawFrame(elapsed / .36);
            else
            {
                timer.Stop();
                if (busyFinished) FinishSwallow();
                else DrawFrame(1);
            }
        }
        else if (phase == Phase.Burst)
        {
            if (elapsed < .66) DrawFrame(elapsed / .66);
            else FinishFeed();
        }
    }

    private void FinishOrbit()
    {
        timer.Stop();
        bool leave = phase == Phase.Leave;
        phase = Phase.Idle;
        comet.Reset();
        world = anchor;
        mirror = false;
        if (leave)
        {
            Hide();
            ReleaseSurface();
            ReleaseEyes();
        }
        SetClickThrough(false);
        if (!leave)
        {
            DrawFrame(0);
            ScheduleEyes();
        }
        onPark();
    }

    private PointF Orbit(double progress)
    {
        const double approach = .125;
        PointF start = Track(.14 * 2 * Math.PI);
        if (progress < approach) return Mix(anchor, start, Smooth(progress / approach));
        if (progress > 1 - approach) return Mix(start, anchor, Smooth((progress - (1 - approach)) / approach));
        double loop = (progress - approach) / (1 - approach * 2);
        return Track((.14 + loop) * 2 * Math.PI);
    }

    private PointF Track(double angle)
    {
        double x = Math.Cos(angle), y = Math.Sin(angle);
        return new PointF(
            (float)(area.Left + area.Width / 2.0 + (area.Width - petWidth - 24) / 2.0 * Math.Sign(x) * Math.Pow(Math.Abs(x), .60)),
            (float)(area.Top + area.Height / 2.0 + (area.Height - petHeight - 24) / 2.0 * Math.Sign(y) * Math.Pow(Math.Abs(y), .60)));
    }

    private static double Smooth(double value) { return value * value * (3 - 2 * value); }
    private static PointF Mix(PointF a, PointF b, double amount)
    {
        return new PointF((float)(a.X + (b.X - a.X) * amount), (float)(a.Y + (b.Y - a.Y) * amount));
    }

    private void DrawFrame(double progress)
    {
        bool flying = phase == Phase.Enter || phase == Phase.Leave;
        int effectSize = flying ? OrbitCanvas : AnimationCanvas;
        int width = phase == Phase.Idle ? petWidth + 8 : effectSize;
        int height = phase == Phase.Idle ? petHeight + 8 : effectSize;
        if (surface == null || surface.Bitmap.Width != width || surface.Bitmap.Height != height)
        {
            ReleaseSurface();
            surface = new LayerSurface(width, height);
        }
        canvasOrigin = new Point((int)Math.Round(world.X - width / 2f), (int)Math.Round(world.Y - height / 2f));
        spriteRect = new RectangleF(world.X - canvasOrigin.X - petWidth / 2f,
            world.Y - canvasOrigin.Y - petHeight / 2f, petWidth, petHeight);
        using (var g = Graphics.FromImage(surface.Bitmap))
        {
            g.Clear(Color.Transparent);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.InterpolationMode = InterpolationMode.HighQualityBilinear;
            if (flying)
            {
                float fade = (float)Smooth(Math.Min(1, (1 - progress) / .12));
                comet.Paint(g, canvasOrigin, width, height, (float)clock.Elapsed.TotalSeconds, petWidth / 200f, fade);
            }
            float alpha = 1;
            if (phase == Phase.Enter) alpha = (float)Math.Min(1, .23 + progress * 7);
            if (phase == Phase.Leave) alpha = (float)Math.Min(1, .10 + (1 - progress) * 7);
            PaintSprite(g, alpha);
            if (shellHover || fileOver) PaintShellHint(g);
            if (phase == Phase.Swallow && progress < 1) PaintSwallow(g, progress);
            if (phase == Phase.Burst) PaintBurst(g, progress);
            g.Flush(FlushIntention.Sync);
        }
        surface.Present(Handle, canvasOrigin.X, canvasOrigin.Y);
    }

    private void PaintSprite(Graphics g, float alpha)
    {
        var renderedSprite = sprite;
        var bounds = spriteRect;
        if (eyesPlaying)
        {
            renderedSprite = eyeMotion.Image;
            bounds.Inflate(spriteRect.Width * EyeMotion.Padding / sprite.Width,
                spriteRect.Height * EyeMotion.Padding / sprite.Height);
        }
        PointF left = new PointF(bounds.Left, bounds.Top);
        PointF right = new PointF(bounds.Right, bounds.Top);
        PointF bottom = new PointF(bounds.Left, bounds.Bottom);
        if (mirror)
        {
            left.X = bounds.Right;
            right.X = bounds.Left;
            bottom.X = bounds.Right;
        }
        var triangle = new[] { left, right, bottom };
        var source = new RectangleF(0, 0, renderedSprite.Width, renderedSprite.Height);
        if (alpha >= 1) g.DrawImage(renderedSprite, triangle, source, GraphicsUnit.Pixel);
        else using (var attributes = new ImageAttributes())
        {
            var matrix = new ColorMatrix { Matrix33 = alpha };
            attributes.SetColorMatrix(matrix);
            g.DrawImage(renderedSprite, triangle, source, GraphicsUnit.Pixel, attributes);
        }
    }

    private PointF Local(PointF point) { return new PointF(point.X - canvasOrigin.X, point.Y - canvasOrigin.Y); }
    private PointF Vortex()
    {
        return new PointF(spriteRect.Left + spriteRect.Width * .62f, spriteRect.Top + spriteRect.Height * .59f);
    }

    private void PaintShellHint(Graphics g)
    {
        PointF center = Vortex();
        float radius = petWidth * (fileOver ? .16f : .13f);
        Color color = fileOver ? Color.FromArgb(240, 255, 216, 139) : Color.FromArgb(150, 151, 224, 255);
        PaintStar(g, new PointF(center.X - radius, center.Y - radius * .46f), fileOver ? 7 : 4, color);
        PaintStar(g, new PointF(center.X + radius * .73f, center.Y + radius * .64f), fileOver ? 5 : 3, color);
    }

    private void PaintSwallow(Graphics g, double progress)
    {
        PointF center = Vortex();
        PointF start = Local(dropOrigin);
        double p = Smooth(progress);
        double turn = p * 5.4;
        double dx = start.X - center.X, dy = start.Y - center.Y;
        float x = center.X + (float)((dx * Math.Cos(turn) - dy * Math.Sin(turn)) * (1 - p));
        float y = center.Y + (float)((dx * Math.Sin(turn) + dy * Math.Cos(turn)) * (1 - p));
        float radius = (float)(10 * (1 - p) + 2);
        using (var fill = new SolidBrush(Color.FromArgb((int)(245 * (1 - progress)), 217, 247, 255)))
        using (var line = new Pen(Color.FromArgb((int)(235 * (1 - progress)), 90, 166, 255), 1.6f))
        {
            g.FillRectangle(fill, x - radius * .68f, y - radius, radius * 1.36f, radius * 2);
            g.DrawRectangle(line, x - radius * .68f, y - radius, radius * 1.36f, radius * 2);
            g.DrawLine(line, x - radius * .36f, y, x + radius * .36f, y);
        }
    }

    private void PaintBurst(Graphics g, double progress)
    {
        PointF core = Vortex();
        for (int i = 0; i < 13; i++)
        {
            double angle = i * 2.399963 + .29;
            double distance = (14 + (1 - (1 - progress) * (1 - progress)) * (54 + (i * 17) % 62)) * (petWidth / 170.0);
            var end = new PointF(core.X + (float)(Math.Cos(angle) * distance), core.Y + (float)(Math.Sin(angle) * distance));
            var start = Mix(core, end, .78 + progress * .14);
            int alpha = (int)(254 * Math.Pow(1 - progress, .70));
            Color light = i % 3 == 0 ? Color.FromArgb(alpha, 255, 207, 115)
                : i % 3 == 1 ? Color.FromArgb(alpha, 94, 235, 255)
                : Color.FromArgb(alpha, 196, 148, 255);
            using (var pen = new Pen(Color.FromArgb(alpha / 2, light), 1.4f)) g.DrawLine(pen, start, end);
            PaintStar(g, end, (float)((3 + i % 4) * (1 - progress * .4)), light);
        }
    }

    private static void PaintStar(Graphics g, PointF center, float radius, Color color)
    {
        float d = radius * .20f;
        using (var brush = new SolidBrush(color))
            g.FillPolygon(brush, new[] {
                new PointF(center.X, center.Y - radius), new PointF(center.X + d, center.Y - d),
                new PointF(center.X + radius, center.Y), new PointF(center.X + d, center.Y + d),
                new PointF(center.X, center.Y + radius), new PointF(center.X - d, center.Y + d),
                new PointF(center.X - radius, center.Y), new PointF(center.X - d, center.Y - d)
            });
    }

    private bool IsShell(Point screenPoint)
    {
        var point = PointToClient(screenPoint);
        float x = (point.X - (spriteRect.Left + spriteRect.Width * .64f)) / (spriteRect.Width * .37f);
        float y = (point.Y - (spriteRect.Top + spriteRect.Height * .57f)) / (spriteRect.Height * .36f);
        return x * x + y * y < 1;
    }

    protected override void OnDragEnter(DragEventArgs e) { UpdateDrop(e); }
    protected override void OnDragOver(DragEventArgs e) { UpdateDrop(e); }
    protected override void OnDragLeave(EventArgs e)
    {
        if (fileOver) { fileOver = false; if (Ready) DrawFrame(0); }
        base.OnDragLeave(e);
    }

    private void UpdateDrop(DragEventArgs e)
    {
        bool allowed = Ready && e.Data.GetDataPresent(DataFormats.FileDrop, false)
            && (e.AllowedEffect & DragDropEffects.Move) != 0 && IsShell(new Point(e.X, e.Y));
        e.Effect = allowed ? DragDropEffects.Move : DragDropEffects.None;
        if (fileOver != allowed && Ready) { fileOver = allowed; DrawFrame(0); }
    }

    protected override void OnDragDrop(DragEventArgs e)
    {
        UpdateDrop(e);
        if (e.Effect != DragDropEffects.Move) return;
        var paths = e.Data.GetData(DataFormats.FileDrop, false) as string[];
        if (paths == null || paths.Length == 0) { e.Effect = DragDropEffects.None; return; }
        // This is a recycle action in our process. Do not ask the drag source to remove files.
        e.Effect = DragDropEffects.None;
        Feed(paths, new Point(e.X, e.Y));
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (!Ready || e.Button != MouseButtons.Left || IsShell(Cursor.Position)) return;
        dragging = true;
        dragStart = Cursor.Position;
        dragAnchor = anchor;
        Capture = true;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (!Ready) return;
        if (dragging)
        {
            Point cursor = Cursor.Position;
            area = Screen.FromPoint(cursor).WorkingArea;
            anchor = new PointF(
                Clamp(dragAnchor.X + cursor.X - dragStart.X, area.Left + petWidth / 2, area.Right - petWidth / 2),
                Clamp(dragAnchor.Y + cursor.Y - dragStart.Y, area.Top + petHeight / 2, area.Bottom - petHeight / 2));
            world = anchor;
            DrawFrame(0);
            return;
        }
        bool hovered = IsShell(Cursor.Position);
        if (shellHover != hovered) { shellHover = hovered; DrawFrame(0); }
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        if (Ready && shellHover) { shellHover = false; DrawFrame(0); }
        base.OnMouseLeave(e);
    }

    protected override void OnMouseUp(MouseEventArgs e) { dragging = false; Capture = false; }
    protected override void OnMouseCaptureChanged(EventArgs e) { if (!Capture) dragging = false; base.OnMouseCaptureChanged(e); }
    protected override void OnMouseDoubleClick(MouseEventArgs e)
    {
        if (Ready && e.Button == MouseButtons.Left && IsShell(Cursor.Position)) SnailContext.OpenBin();
        base.OnMouseDoubleClick(e);
    }

    private static float Clamp(float value, int min, int max) { return Math.Max(min, Math.Min(max, value)); }
    private void ReleaseSurface() { if (surface != null) { surface.Dispose(); surface = null; } }
    private void ReleaseEyes() { if (eyeMotion != null) { eyeMotion.Dispose(); eyeMotion = null; } }
    private void SetClickThrough(bool enabled)
    {
        int style = GetWindowLong(Handle, -20);
        SetWindowLong(Handle, -20, enabled ? style | 0x20 : style & ~0x20);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            eyeDelay.Dispose();
            timer.Dispose();
            ReleaseSurface();
            ReleaseEyes();
            sprite.Dispose();
        }
        base.Dispose(disposing);
    }

    [DllImport("user32.dll", EntryPoint = "GetWindowLongW")]
    private static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongW")]
    private static extern int SetWindowLong(IntPtr window, int index, int value);
}
