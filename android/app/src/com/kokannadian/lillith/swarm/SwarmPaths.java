package com.kokannadian.lillith.swarm;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;

/**
 * One app-private folder per swarm project. A bot path is only accepted when it is relative,
 * has no "..", "." or empty parts, no backslashes, drive letters or control characters, and no
 * part of it is a symbolic link. The resolved path must stay under the project's real folder.
 */
final class SwarmPaths {
    static final int MAX_PATH = 200;
    static final int MAX_FILE_BYTES = 32 * 1024;

    private SwarmPaths() {}

    static final class Refused extends Exception {
        Refused(String m) {
            super(m);
        }
    }

    /** Creates (if needed) and returns the real project folder. */
    static File projectDir(File projectsRoot, String project) throws Refused {
        if (project == null || !project.matches("[a-z0-9][a-z0-9_-]{0,40}")) throw new Refused("bad project name");
        try {
            Files.createDirectories(projectsRoot.toPath());
            if (Files.isSymbolicLink(projectsRoot.toPath())) throw new Refused("projects folder is a link");
            Path p = projectsRoot.toPath().resolve(project);
            if (Files.isSymbolicLink(p)) throw new Refused("project folder is a link");
            Files.createDirectories(p);
            if (!Files.isDirectory(p, LinkOption.NOFOLLOW_LINKS)) throw new Refused("project folder is not a folder");
            return p.toFile().getCanonicalFile();
        } catch (IOException e) {
            throw new Refused("can't make the project folder: " + e.getMessage());
        }
    }

    /** Resolves a bot-given relative path inside {@code root} (canonical), or throws. May not exist yet. */
    static File resolve(File root, String rel) throws Refused {
        if (rel == null) throw new Refused("no path");
        String s = rel.trim();
        if (s.isEmpty()) throw new Refused("empty path");
        if (s.length() > MAX_PATH) throw new Refused("path too long");
        if (s.startsWith("/") || s.startsWith("\\") || s.matches("^[A-Za-z]:.*")) {
            throw new Refused("absolute paths are refused: " + s);
        }
        if (s.indexOf('\\') >= 0) throw new Refused("backslashes are refused: " + s);
        if (s.startsWith("~")) throw new Refused("paths starting with ~ are refused: " + s);
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < 0x20 || c == 0x7f) throw new Refused("control characters in path");
        }
        Path cur = root.toPath();
        for (String part : s.split("/", -1)) {
            if (part.isEmpty()) throw new Refused("empty path part: " + s);
            if (part.equals(".") || part.equals("..")) throw new Refused("'.' and '..' are refused: " + s);
            cur = cur.resolve(part);
            if (Files.isSymbolicLink(cur)) throw new Refused("symbolic links are refused: " + s);
        }
        try {
            // Belt and braces: the deepest existing ancestor, resolved for real, must be inside root.
            Path probe = cur;
            while (probe != null && !Files.exists(probe, LinkOption.NOFOLLOW_LINKS)) probe = probe.getParent();
            if (probe == null) throw new Refused("path escapes the project folder: " + s);
            String real = probe.toFile().getCanonicalPath();
            String base = root.getCanonicalPath();
            if (!(real.equals(base) || real.startsWith(base + File.separator))) {
                throw new Refused("path escapes the project folder: " + s);
            }
        } catch (IOException e) {
            throw new Refused("can't check the path: " + s);
        }
        return cur.toFile();
    }

    /** Relative path with '/' separators, for display and the audit log. */
    static String relative(File root, File f) {
        return root.toPath().relativize(f.toPath()).toString().replace(File.separatorChar, '/');
    }
}
