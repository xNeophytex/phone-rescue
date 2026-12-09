LIBIMOBILEDEVICE - HERKUNFT UND LIZENZ
=====================================

Was liegt hier?
  idevicebackup2.exe  erstellt und spielt iPhone-Backups zurueck (iTunes-Format)
  idevice_id.exe      listet angeschlossene iOS-Geraete
  *.dll               die dazu noetigen Bibliotheken (libimobiledevice, libplist,
                      libusbmuxd, OpenSSL, iconv, ...)

Herkunft
  Fertiger Windows-Build (x64) aus dem Projekt
  https://github.com/jrjr/libimobiledevice-windows
  Release: v20261129-74585f8 (Datei libimobile-suite-latest_w64.zip, 29.11.2026)
  Der Build entspricht libimobiledevice 1.4.0 (Upstream-Tag 1.4.0), die Werkzeuge
  melden sich als "idevicebackup2 1.4.0".
  Die Dateien wurden unveraendert uebernommen; einige nicht benoetigte Werkzeuge
  (z. B. idevicesyslog.exe, iproxy.exe) wurden entfernt, sonst nichts geaendert.

Lizenz
  libimobiledevice und die mitgelieferten Bibliotheken stehen unter der
  GNU Lesser General Public License, Version 2.1 (LGPL-2.1).
  Der vollstaendige Lizenztext liegt hier als LICENSE-LGPL-2.1.txt bei.

  Android Rescue startet diese Werkzeuge als eigene Programme (Prozesse) und
  bindet sie nicht ein - die Lizenz der Werkzeuge bleibt also ihre eigene.
  Quelltext: https://github.com/libimobiledevice (und die dort verlinkten
  Bibliotheken libplist, libusbmuxd, libimobiledevice-glue, libtatsu).

Noetig auf Windows
  Die Werkzeuge sprechen ueber Apples usbmuxd mit dem iPhone. Diesen Dienst
  installiert Apples "Apple Mobile Device Support" (aus dem iTunes-Installer
  oder der App "Apple Geraete"). iTunes selbst muss nicht geoeffnet werden.
  Fehlt der Dienst, melden die Werkzeuge "Unable to retrieve device list".

Kein Internet, keine Konten
  Die Werkzeuge laufen ausschliesslich lokal ueber USB. Android Rescue laedt
  nichts nach und sendet nichts nach aussen.
