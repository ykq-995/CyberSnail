from pathlib import Path
import sys
import uuid
import msilib as msi
from msilib import schema, sequence


def build(exe: Path, icon: Path, package: Path) -> None:
    product = "{29E27DC3-CB5E-4CAF-BF42-FD30447B4DF1}"
    upgrade = "{EF9E8E1E-BC29-4408-A1CA-5946F9D6AFCA}"
    version = "1.2.0"
    db = msi.init_database(str(package), schema, "Cyber Snail", product, version, "Cyber Snail")
    summary = db.GetSummaryInformation(10)
    summary.SetProperty(msi.PID_TEMPLATE, "Intel;1033")
    summary.SetProperty(msi.PID_WORDCOUNT, 10)  # Compressed source, no elevated privileges.
    summary.SetProperty(msi.PID_REVNUMBER, "{" + str(uuid.uuid4()).upper() + "}")
    summary.SetProperty(msi.PID_APPNAME, "Cyber Snail")
    summary.Persist()

    def write(table, *rows):
        msi.add_data(db, table, rows)

    write("Property", ("UpgradeCode", upgrade), ("INSTALLLEVEL", "1"),
          ("ARPPRODUCTICON", "CyberSnail.ico"), ("DefaultUIFont", "NormalFont"),
          ("SecureCustomProperties", "OLDPRODUCTS"))
    write("Upgrade", (upgrade, None, version, None, 0, None, "OLDPRODUCTS"))
    write("Directory", ("TARGETDIR", None, "SourceDir"),
          ("LocalAppDataFolder", "TARGETDIR", "."),
          ("INSTALLDIR", "LocalAppDataFolder", "CYBERS~1|CyberSnail"),
          ("ProgramMenuFolder", "TARGETDIR", "."))
    write("Feature", ("Main", None, "Cyber Snail", "Desktop pet", 1, 1, None, 0))
    write("Component", ("App", "{E3249F38-55E8-4A2F-83EE-4601B19A1231}", "INSTALLDIR", 4, None, "InstalledMarker"))
    write("FeatureComponents", ("Main", "App"))
    write("Registry", ("InstalledMarker", 1, r"Software\CyberSnail", "Installed", "#1", "App"))
    write("Shortcut", ("StartSnail", "ProgramMenuFolder", "CYBERS~1|Cyber Snail", "App", "[#AppExe]", None,
                       "Open the Cyber Snail desktop pet", None, None, None, 1, "INSTALLDIR"))
    write("Icon", ("CyberSnail.ico", msi.Binary(str(icon))))

    cabinet = msi.CAB("snail.cab")
    order, _ = cabinet.append(str(exe), exe.name, "AppExe")
    write("File", ("AppExe", "App", "CYBERS~1.EXE|CyberSnail.exe", exe.stat().st_size,
                   version + ".0", None, 16384, order))
    cabinet.commit(db)

    write("TextStyle", ("NormalFont", "Segoe UI", 9, None, 0), ("TitleFont", "Segoe UI", 15, None, 1))
    write("Dialog", ("Welcome", 50, 50, 340, 170, 3, "Cyber Snail Setup", "Install", "Install", "Cancel"),
          ("Finished", 50, 50, 340, 155, 3, "Cyber Snail Setup", "Close", "Close", "Close"))
    write("Control",
          ("Welcome", "Title", "Text", 20, 17, 300, 24, 3, None, r"{\TitleFont}Install Cyber Snail", None, None),
          ("Welcome", "Description", "Text", 20, 51, 295, 57, 3, None,
           "Adds Cyber Snail to your Start menu for this Windows account.\r\nNo administrator access or startup changes are required.", None, None),
          ("Welcome", "Install", "PushButton", 192, 133, 60, 19, 3, None, "&Install", "Cancel", None),
          ("Welcome", "Cancel", "PushButton", 260, 133, 60, 19, 3, None, "Cancel", "Install", None),
          ("Finished", "Title", "Text", 20, 17, 300, 24, 3, None, r"{\TitleFont}Cyber Snail installed", None, None),
          ("Finished", "Description", "Text", 20, 51, 295, 45, 3, None,
           "Open Cyber Snail from the Start menu. The default shortcut is Ctrl+Alt+F10.", None, None),
          ("Finished", "Close", "PushButton", 260, 115, 60, 19, 3, None, "&Finish", "Close", None))
    write("ControlEvent", ("Welcome", "Install", "EndDialog", "Return", "1", 1),
          ("Welcome", "Cancel", "EndDialog", "Exit", "1", 1), ("Finished", "Close", "EndDialog", "Return", "1", 1))
    write("InstallUISequence", *(row for row in sequence.InstallUISequence if row[2] > 0),
          ("Welcome", "NOT Installed AND UILevel >= 5", 1100),
          ("Finished", "NOT Installed AND UILevel >= 5", -1))
    write("InstallExecuteSequence", *(row for row in sequence.InstallExecuteSequence if row[0] != "RemoveExistingProducts"),
          ("RemoveExistingProducts", "OLDPRODUCTS", 1501))
    db.Commit()


if __name__ == "__main__":
    base = Path(__file__).resolve().parent
    build(base / "build" / "CyberSnail.exe", base / "assets" / "Pet.ico", Path(sys.argv[1]).resolve())
