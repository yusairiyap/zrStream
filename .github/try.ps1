param($who)
Add-Type @"
using System; using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)] public struct Key { public Guid G; public int P; }
[StructLayout(LayoutKind.Explicit, Size = 24)] public struct Var { [FieldOffset(0)] public ushort T; [FieldOffset(8)] public uint V; }
[ComImport, Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IPolicyConfig {
  void A(); void B(); void C(); void D(); void E(); void F(); void G(); void H();
  [PreserveSig] int GetPropertyValue([MarshalAs(UnmanagedType.LPWStr)] string id, int fx, ref Key k, out Var v);
  [PreserveSig] int SetPropertyValue([MarshalAs(UnmanagedType.LPWStr)] string id, int fx, ref Key k, ref Var v);
}
public static class Fx {
  static IPolicyConfig P() { return (IPolicyConfig)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9"))); }
  static Key K = new Key { G = new Guid("1da5d803-d492-4edd-8c23-e0c0ffee7f0e"), P = 5 };
  public static string Get(string id, int fx) { Var v; var k = K; int r = P().GetPropertyValue(id, fx, ref k, out v); return r.ToString("x") + " kind " + v.T + " value " + v.V; }
  public static string Set(string id, int fx, int t, uint n) { var v = new Var { T = (ushort)t, V = n }; var k = K; return P().SetPropertyValue(id, fx, ref k, ref v).ToString("x"); }
}
"@
$id = (Get-PnpDevice -Class AudioEndpoint | Where-Object FriendlyName -Like 'Speakers (VB-Audio*' | Select-Object -First 1).InstanceId -replace '.*MMDEVAPI\\', ''
$id = $id.ToLower()
$g = $id -replace '.*\.', ''
$at = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$g"
function kept { foreach ($s in 'FxProperties', 'Properties') { $v = (Get-ItemProperty "$at\$s" -ErrorAction SilentlyContinue).'{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5'; "    kept in ${s}: $(if ($null -eq $v) { 'nothing' } else { $v })" } }
"=== $who : $(whoami), admin: $(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators'))"
"$id"
kept
foreach ($fx in 1, 0) { "get fx=$fx : $([Fx]::Get($id, $fx))" }
foreach ($w in @(1, 19, 1), @(1, 19, 0), @(1, 0, 0), @(1, 19, 1), @(1, 0, 0), @(0, 19, 1), @(0, 19, 0), @(0, 0, 0)) {
  "set fx=$($w[0]) kind=$($w[1]) value=$($w[2]) : $([Fx]::Set($id, $w[0], $w[1], $w[2])), get $([Fx]::Get($id, $w[0]))"
  kept
}
"the registry by hand:"
try { Set-ItemProperty "$at\FxProperties" '{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5' 1 -Type DWord -ErrorAction Stop; "    may be written" } catch { "    $_" }
