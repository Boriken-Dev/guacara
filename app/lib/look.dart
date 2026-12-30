import 'package:caney/appearance.dart';
import 'package:material_ui/material_ui.dart';

/// The app's colour.
const seed = Color(0xFF2F5D8A);

/// Guácara's own look: the one a person has who chose none.
final guacaraLook = AppLook.fromSeed('guacara', 'Guácara', seed);

/// The looks the person chooses from, the default first.
final looks = [guacaraLook, ...BasicLooks.all];

/// The languages the app's own words are in: caney's are in more, and one page in two languages is worse than one in English.
const words = WordPack(
  strings: {
    'en': {
      'look.guacara.name': 'Guácara',
      // What few people change in a form, folded.
      'form.moreSettings': 'Advanced',
    },
  },
);
