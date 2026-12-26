import os, sys, threading, traceback, ctypes
from pathlib import Path
root = Path(__file__).resolve().parent
os.chdir(root)
def error():
    ctypes.windll.user32.MessageBoxW(None, traceback.format_exc(), "Abbot", 16)
try:
    import wx, device, main
except Exception:
    error()
    raise

class Output:
    def __init__(self, box):
        self.box = box
    def write(self, text):
        wx.CallAfter(self.append, text)
        return len(text)
    def append(self, text):
        if self.box.GetLastPosition() > 64000:
            self.box.Clear()
        self.box.AppendText(text)
    def flush(self):
        pass

class Window(wx.Frame):
    def __init__(self):
        super().__init__(None, title="Abbot  ·  Android")
        self.SetIcon(wx.Icon(str(root / "Abbot.ico"), wx.BITMAP_TYPE_ICO))
        self.busy = self.closing = False
        self.stop = threading.Event()
        panel = wx.Panel(self)
        layout = wx.BoxSizer(wx.VERTICAL)
        def add(control):
            layout.Add(control, 0, wx.EXPAND | wx.LEFT | wx.RIGHT | wx.TOP, 16)
            return control
        self.state = add(wx.StaticText(panel, label="连接手机"))
        self.state.SetFont(self.state.GetFont().Larger().Bold())
        add(wx.StaticText(panel, label="用数据线连接手机，开启 USB 调试并在手机上允许授权。\n开始前请打开广告任务页面，保持竖屏。"))
        row = add(wx.BoxSizer(wx.HORIZONTAL))
        self.list = wx.Choice(panel)
        row.Add(self.list, 1, wx.ALIGN_CENTER_VERTICAL)
        def button(label, callback):
            b = wx.Button(panel, label=label)
            row.Add(b, 0, wx.LEFT, 8)
            b.Bind(wx.EVT_BUTTON, callback)
            return b
        self.refresh = button("刷新设备", lambda e:self.run(False))
        row = add(wx.BoxSizer(wx.HORIZONTAL))
        row.Add(wx.StaticText(panel, label="点击上限（0 为不限）"), 0, wx.ALIGN_CENTER_VERTICAL)
        self.limit = wx.SpinCtrl(panel, min=0, max=99999, initial=2)
        row.Add(self.limit, 0, wx.ALIGN_CENTER_VERTICAL)
        row.AddStretchSpacer()
        self.start = button("开始", lambda e:self.run(True))
        self.end = button("停止", self.cancel)
        add(wx.StaticText(panel, label="运行日志"))
        box = wx.TextCtrl(panel, style=wx.TE_MULTILINE | wx.TE_READONLY)
        layout.Add(box, 1, wx.EXPAND | wx.ALL, 16)
        sys.stdout = sys.stderr = Output(box)
        panel.SetSizer(layout)
        self.SetMinClientSize(self.FromDIP((520,350)))
        self.SetClientSize(self.FromDIP((620,460)))
        self.Centre()
        self.Bind(wx.EVT_CLOSE, self.close)
        self.run(False)

    def cancel(self, event):
        self.stop.set()
        self.end.Disable()
        self.state.SetLabel("正在停止…")

    def close(self, event):
        if self.busy:
            self.closing = True
            self.cancel(event)
            if event.CanVeto():
                event.Veto()
        else:
            self.Destroy()

    def run(self, start):
        if self.busy:
            return
        self.busy = True
        self.stop.clear()
        for control in (self.start,self.refresh,self.list,self.limit):
            control.Disable()
        self.end.Enable(start)
        self.state.SetLabel("正在运行" if start else "正在检测设备…")
        serial = self.list.GetStringSelection()
        limit = self.limit.GetValue()
        def worker():
            found = []
            status = "已停止"
            try:
                if start:
                    device.serial = serial
                    sys.argv = ["main.py","--backend","adb","--max",str(limit)]
                    if main.main(self.stop) is False:
                        status = "任务已暂停，请查看日志后重新开始"
                else:
                    for name, state in device.AdbDevice.list_devices():
                        if state == "device":
                            found.append(name)
                        else:
                            print(name, state, "请检查连接并允许 USB 调试，然后刷新。")
                    status = "设备已就绪" if found else "未发现已授权的设备，请连接后刷新"
            except (Exception, SystemExit):
                traceback.print_exc()
                status = "运行失败，请查看日志"
            finally:
                device.serial = None
                wx.CallAfter(self.done, start, found, status)
        threading.Thread(target=worker,daemon=True).start()

    def done(self, start, found, status):
        self.busy = False
        if self.closing:
            self.Destroy()
            return
        if not start:
            self.list.SetItems(found)
            if found:
                self.list.SetSelection(0)
        self.state.SetLabel(status)
        self.end.Disable()
        for control in (self.refresh,self.list,self.limit):
            control.Enable()
        self.start.Enable(self.list.GetSelection() != wx.NOT_FOUND)

try:
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("Abbot.Android.Desktop")
    app = wx.App(False)
    lock = wx.SingleInstanceChecker("Abbot-" + wx.GetUserId())
    if lock.IsAnotherRunning():
        wx.MessageBox("Abbot 已经在运行。", "Abbot")
    else:
        window = Window()
        window.Show()
        app.MainLoop()
except Exception:
    error()
