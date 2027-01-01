import ctypes,sys
X=ctypes.CDLL('libX11.so.6'); X.XOpenDisplay.restype=ctypes.c_void_p
X.XInternAtom.argtypes=[ctypes.c_void_p,ctypes.c_char_p,ctypes.c_int]; X.XInternAtom.restype=ctypes.c_ulong
class CM(ctypes.Structure): _fields_=[('type',ctypes.c_int),('serial',ctypes.c_ulong),('send_event',ctypes.c_int),('display',ctypes.c_void_p),('window',ctypes.c_ulong),('message_type',ctypes.c_ulong),('format',ctypes.c_int),('l',ctypes.c_long*5),('pad',ctypes.c_long*24)]
d=X.XOpenDisplay(None); w=int(sys.argv[1]); e=CM(); e.type=33; e.window=w; e.message_type=X.XInternAtom(d,b'WM_PROTOCOLS',0); e.format=32; e.l[0]=X.XInternAtom(d,b'WM_DELETE_WINDOW',0)
X.XSendEvent.argtypes=[ctypes.c_void_p,ctypes.c_ulong,ctypes.c_int,ctypes.c_long,ctypes.c_void_p]
X.XSendEvent(d,w,0,0,ctypes.byref(e)); X.XSync.argtypes=[ctypes.c_void_p,ctypes.c_int]; X.XSync(d,0)
