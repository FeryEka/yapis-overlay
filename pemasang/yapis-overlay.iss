; Pemasang Yapis Overlay. Tidak butuh hak admin.
; Buat: ISCC.exe pemasang\yapis-overlay.iss  (exe dan daftar lisensi harus sudah ada di target\rilis)
#define Sumber "..\target\rilis"
#define Versi GetStringFileInfo(Sumber + "\yapis-overlay.exe", "ProductVersion")

[Setup]
AppId={{6E0B6C55-3C0E-4C55-9B0E-7A2C41D3F8A1}
AppName=Yapis Overlay
AppVersion={#Versi}
AppVerName=Yapis Overlay {#Versi}
AppPublisher=RykaraLabs
AppPublisherURL=https://github.com/FeryEka/yapis-overlay
AppCopyright=© 2026 RykaraLabs
VersionInfoVersion={#Versi}
DefaultDirName={localappdata}\Programs\Yapis Overlay
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 versi 2004, syarat supaya overlay tersembunyi dari OBS
MinVersion=10.0.19041
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableWelcomePage=yes
AppMutex=Local\YapisOverlaySatu
SetupIconFile=..\aset\ikon.ico
UninstallDisplayIcon={app}\yapis-overlay.exe
UninstallDisplayName=Yapis Overlay
OutputDir={#Sumber}
OutputBaseFilename=Pasang-Yapis-Overlay-{#Versi}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "{#Sumber}\yapis-overlay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Sumber}\LISENSI-PIHAK-KETIGA.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LISENSI.txt"; Flags: ignoreversion

[Tasks]
Name: desktop; Description: "Buat ikon di desktop"

[Icons]
Name: "{autoprograms}\Yapis Overlay"; Filename: "{app}\yapis-overlay.exe"; Comment: "Chat live di atas game"
Name: "{autodesktop}\Yapis Overlay"; Filename: "{app}\yapis-overlay.exe"; Comment: "Chat live di atas game"; Tasks: desktop

[Run]
Filename: "{app}\yapis-overlay.exe"; Description: "Buka Yapis Overlay"; Flags: nowait postinstall skipifsilent

[Messages]
SetupAppTitle=Pemasang
SetupWindowTitle=Pemasang %1
UninstallAppFullTitle=Hapus %1
ButtonNext=&Lanjut
ButtonBack=&Kembali
ButtonInstall=&Pasang
ButtonCancel=Batal
ButtonFinish=&Selesai
ButtonYes=&Ya
ButtonNo=&Tidak
SetupAppRunningError=%1 sedang terbuka.%n%nTutup dulu lewat ikon kuning dekat jam, lalu klik OK. Klik Cancel untuk batal.
UninstallAppRunningError=%1 sedang terbuka.%n%nTutup dulu lewat ikon kuning dekat jam, lalu klik OK. Klik Cancel untuk batal.
WizardSelectTasks=Pilihan
SelectTasksDesc=Mau dibuatkan apa saja?
SelectTasksLabel2=Pilih yang kamu mau, lalu klik Lanjut.
WizardReady=Siap dipasang
ReadyLabel1=[name] siap dipasang di komputermu.
ReadyLabel2a=Klik Pasang untuk mulai.
ReadyLabel2b=Klik Pasang untuk mulai.
ReadyMemoTasks=Pilihan:
WizardInstalling=Memasang
InstallingLabel=Tunggu sebentar.
StatusExtractFiles=Menyalin file...
FinishedHeadingLabel=Yapis Overlay sudah terpasang
FinishedLabel=[name] siap dipakai. Buka lewat ikonnya.
FinishedLabelNoIcons=[name] siap dipakai.
ClickFinish=Klik Selesai untuk menutup pemasang.
ExitSetupTitle=Batal memasang?
ExitSetupMessage=Pemasangan belum selesai. Yakin mau keluar?
ConfirmUninstall=Hapus %1 dari komputer ini?
UninstalledAll=%1 sudah dihapus.
