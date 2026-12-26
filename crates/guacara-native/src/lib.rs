//! The one native file the desktop app ships. It exports the C surfaces of guatiao and of its forms, which the app's
//! Dart packages call, and offers the app's kind as a provider.

// Named so that its C surface is in the file.
use guatiao_intake as _;

guatiao::providers!(guacara_app::AppProvider);
