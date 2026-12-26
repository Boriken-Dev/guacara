import 'package:caney/shell.dart';
import 'package:material_ui/material_ui.dart';

import 'brand.dart';

/// The settings page's last part: which Guácara this is, and under what license.
class AboutGuacara extends StatelessWidget {
  const AboutGuacara({super.key});

  @override
  Widget build(BuildContext context) => SettingsGroup(
    title: 'About',
    children: [
      SettingsRow(
        leading: const GuacaraMark(size: 40),
        title: 'Guácara $appVersion',
        description:
            'By Boriken Dev, under the Mozilla Public License 2.0. A guácara is a cave: it keeps nothing itself, and '
            'secrets kept elsewhere are reached through it.',
        control: OutlinedButton(
          onPressed: () => showLicensePage(
            context: context,
            applicationName: 'Guácara',
            applicationVersion: appVersion,
            applicationLegalese: '© 2026 Boriken Dev. MPL-2.0.',
            applicationIcon: const Padding(
              padding: EdgeInsets.all(12),
              child: GuacaraMark(size: 72),
            ),
          ),
          child: const Text('Licenses'),
        ),
      ),
    ],
  );
}
