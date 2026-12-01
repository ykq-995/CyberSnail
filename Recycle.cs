using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

internal static class Recycle
{
    // RecycleItem has a separate entry point from the shell's permanent RemoveItem.
    // The latter is deliberately absent from this interface.
    private static Guid recycleFolder = new Guid("B7534046-3ECB-4C18-BE4E-64CD4CB7D6AC");
    private static Guid shellItemId = typeof(IShellItem).GUID;
    private static Guid transferId = typeof(ITransferSource).GUID;
    private static Guid transferHandler = new Guid("D5E346A1-F753-4932-B403-4574800E2498");

    internal sealed class Result
    {
        internal int Succeeded;
        internal readonly List<string> Failed = new List<string>();
    }

    internal static Result Send(string[] paths)
    {
        var result = new Result();
        var candidates = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (string input in paths)
        {
            try
            {
                string path = Path.GetFullPath(input);
                string root = Path.GetPathRoot(path);
                if (root == path || new DriveInfo(root).DriveType != DriveType.Fixed)
                    throw new IOException("仅支持本机固定磁盘上的文件和文件夹。");
                candidates.Add(path.TrimEnd(Path.DirectorySeparatorChar));
            }
            catch (Exception error) { result.Failed.Add(Failure(input, error)); }
        }

        var recycledDirectories = new List<string>();
        foreach (string path in candidates.OrderBy(path => path.Length))
        {
            if (recycledDirectories.Any(parent => path.StartsWith(parent, StringComparison.OrdinalIgnoreCase)))
                continue;
            bool directory = Directory.Exists(path);
            try
            {
                SendOne(path);
                result.Succeeded++;
                if (directory) recycledDirectories.Add(path + Path.DirectorySeparatorChar);
            }
            catch (Exception error) { result.Failed.Add(Failure(path, error)); }
        }
        return result;
    }

    private static string Failure(string path, Exception error)
    {
        string name;
        try { name = Path.GetFileName(path); }
        catch (ArgumentException) { name = null; }
        if (String.IsNullOrEmpty(name)) name = path;
        return name + "（" + error.Message + "）";
    }

    private static void SendOne(string path)
    {
        if (!File.Exists(path) && !Directory.Exists(path)) throw new FileNotFoundException("找不到项目。");
        IShellItem item = null, parent = null, destination = null, recycled = null;
        object source = null;
        try
        {
            Check(SHCreateItemFromParsingName(path, IntPtr.Zero, ref shellItemId, out item));
            Check(item.GetParent(out parent));
            Check(parent.BindToHandler(IntPtr.Zero, ref transferHandler, ref transferId, out source));
            Check(SHGetKnownFolderItem(ref recycleFolder, 0, IntPtr.Zero, ref shellItemId, out destination));
            Check(((ITransferSource)source).RecycleItem(item, destination, 0, out recycled));
            if (recycled == null) throw new IOException("Windows 未确认项目已进入回收站。");
        }
        finally
        {
            Release(recycled);
            Release(destination);
            Release(source);
            Release(parent);
            Release(item);
        }
    }

    private static void Release(object value)
    {
        if (value != null) Marshal.ReleaseComObject(value);
    }

    private static void Check(int result)
    {
        if (result < 0) Marshal.ThrowExceptionForHR(result);
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern int SHCreateItemFromParsingName(string path, IntPtr bind, ref Guid iid, out IShellItem item);
    [DllImport("shell32.dll", ExactSpelling = true)]
    private static extern int SHGetKnownFolderItem(ref Guid folder, uint flags, IntPtr token, ref Guid iid, out IShellItem item);

    [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellItem
    {
        [PreserveSig] int BindToHandler(IntPtr context, ref Guid handler, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object result);
        [PreserveSig] int GetParent(out IShellItem parent);
    }

    [ComImport, Guid("00ADB003-BDE9-45C6-8E29-D09F9353E108"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITransferSource
    {
        [PreserveSig] int Advise(IntPtr sink, out uint cookie);
        [PreserveSig] int Unadvise(uint cookie);
        [PreserveSig] int SetProperties(IntPtr changes);
        [PreserveSig] int OpenItem(IShellItem item, uint flags, ref Guid iid, out IntPtr resources);
        [PreserveSig] int MoveItem(IShellItem source, IShellItem destination, [MarshalAs(UnmanagedType.LPWStr)] string name, uint flags, out IShellItem result);
        [PreserveSig] int RecycleItem(IShellItem source, IShellItem destination, uint flags, out IShellItem result);
    }
}
