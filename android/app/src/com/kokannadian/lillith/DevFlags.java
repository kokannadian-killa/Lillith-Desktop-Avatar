package com.kokannadian.lillith;

/**
 * Explicit build flag for the developer drawer (tier override, mock auth, simulate offline,
 * refresh / clear cache). It is NOT tied to the signing key: the APK Ko installs is signed with the
 * debug key, so the drawer is gated on this constant instead. It is committed as {@code false}, so
 * every APK built from the repository ships with the drawer absent. A developer build turns it on
 * only by setting {@code LILLITH_DEV_DRAWER=1} while running android/build-apk.sh, which flips this
 * one line for that build and restores the file afterwards.
 */
final class DevFlags {
    static final boolean DEV_DRAWER = false;

    private DevFlags() {}
}
