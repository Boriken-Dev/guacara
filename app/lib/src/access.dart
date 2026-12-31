import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';

/// What a level lets another machine or program do, in words.
String accessWords(MachineAccess access) => switch (access) {
  MachineAccess.none => 'Nothing, until you add a key or a secret by name.',
  MachineAccess.read =>
    'See and read every item in your vaults, but no private key.',
  MachineAccess.modify => 'See, read, add and change every item in your vaults, but read no private key.',
  MachineAccess.full => 'Everything: also remove items, sign in with your SSH keys, and read the private keys themselves.',
};

/// Asks what another machine or program may do, and says what the level chosen means.
class AccessChoice extends StatelessWidget {
  const AccessChoice({
    super.key,
    required this.selected,
    required this.onChanged,
  });

  final MachineAccess selected;
  final ValueChanged<MachineAccess>? onChanged;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    mainAxisSize: MainAxisSize.min,
    children: [
      SegmentedChoice<MachineAccess>(
        label: 'What it may do here',
        options: accessOptions,
        selected: selected,
        onChanged: onChanged,
      ),
      const SizedBox(height: 8),
      Text(accessWords(selected)),
      if (selected != MachineAccess.none) ...[
        const SizedBox(height: 4),
        Text(
          'Vaults you add later count too. It gets nothing from a vault that is locked.',
          style: TextStyle(color: LookTokens.of(context).muted),
        ),
      ],
    ],
  );
}

/// The levels to choose from.
const accessOptions = [
  SegmentOption(value: MachineAccess.none, label: 'None'),
  SegmentOption(value: MachineAccess.read, label: 'Read'),
  SegmentOption(value: MachineAccess.modify, label: 'Modify'),
  SegmentOption(value: MachineAccess.full, label: 'Full'),
];
