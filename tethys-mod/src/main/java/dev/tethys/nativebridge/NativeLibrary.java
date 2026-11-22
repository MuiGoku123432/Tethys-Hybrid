package dev.tethys.nativebridge;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HexFormat;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.Locale;
import java.util.zip.ZipInputStream;
import net.jpountz.lz4.LZ4FrameInputStream;
import org.slf4j.LoggerFactory;

/** Extracts and loads the Tethys native from the mod jar's LZ4 zip resource. */
public final class NativeLibrary {
    private static final Pattern ENTRY_NAME =
            Pattern.compile("tethys_(x86_64|aarch64)_(linux|macos|windows)\\.(so|dylib|dll)");

    private static final String RESOURCE = "/natives/tethys/tethys_natives.zip.l4z";
    private static final String OVERRIDE_PROPERTY = "tethys.native.path";

    private static boolean loaded;

    private NativeLibrary() {}

    /**
     * Loads the Tethys native once. Call only from logical-server code paths, never from the mod
     * constructor or generator construction. A set {@code tethys.native.path} property wins over the
     * jar archive (dev runs and tests).
     */
    public static synchronized void ensureLoaded(Path gameDir) {
        if (loaded) {
            return;
        }
        String override = System.getProperty(OVERRIDE_PROPERTY);
        Path library;
        if (override != null) {
            library = Path.of(override);
        } else {
            try {
                library = extract(readArchive(), gameDir.resolve(".tethys/natives"),
                        entryName(System.getProperty("os.name"), System.getProperty("os.arch")));
            } catch (IOException e) {
                throw new IllegalStateException("could not extract the Tethys native", e);
            }
        }
        System.load(library.toAbsolutePath().toString());
        loaded = true;
        LoggerFactory.getLogger(NativeLibrary.class).info("Tethys native loaded from {}", library.toAbsolutePath());
    }

    private static byte[] readArchive() throws IOException {
        try (InputStream in = NativeLibrary.class.getResourceAsStream(RESOURCE)) {
            if (in == null) {
                throw new IllegalStateException("mod jar carries no Tethys native archive");
            }
            return in.readAllBytes();
        }
    }

    /** Archive entry name for a platform, mapped like Sable: unknown operating systems fall back to linux. */
    static String entryName(String osName, String osArch) {
        String os = osName.toLowerCase(Locale.ROOT);
        String platform;
        String ext;
        if (os.contains("mac") || os.contains("darwin")) {
            platform = "macos";
            ext = "dylib";
        } else if (os.contains("win")) {
            platform = "windows";
            ext = "dll";
        } else {
            if (!os.contains("linux")) {
                LoggerFactory.getLogger(NativeLibrary.class)
                        .warn("Unrecognised operating system {}, assuming linux", osName);
            }
            platform = "linux";
            ext = "so";
        }
        String arch = osArch.toLowerCase(Locale.ROOT);
        String archName = arch.contains("aarch64") || arch.contains("arm") ? "aarch64" : "x86_64";
        return "tethys_" + archName + "_" + platform + "." + ext;
    }

    /**
     * Writes the archive entry named exactly {@code entryName} into a directory keyed by the archive
     * hash and returns its path. Other entries are skipped; no path is ever built from an entry name.
     */
    static Path extract(byte[] archive, Path nativesRoot, String entryName) throws IOException {
        if (!ENTRY_NAME.matcher(entryName).matches()) {
            throw new IllegalArgumentException("not a Tethys native entry name: " + entryName);
        }
        Path dir = nativesRoot.resolve(hash16(archive));
        Files.createDirectories(dir);
        Path target = dir.resolve(entryName);

        try (ZipInputStream zip = new ZipInputStream(new LZ4FrameInputStream(new ByteArrayInputStream(archive)))) {
            for (ZipEntry entry; (entry = zip.getNextEntry()) != null; ) {
                if (!entry.getName().equals(entryName)) {
                    continue;
                }
                byte[] bytes = zip.readAllBytes();
                if (hasLength(target, bytes.length)) {
                    return target;
                }
                Path tmp = Files.createTempFile(dir, "tethys-", ".tmp");
                try {
                    Files.write(tmp, bytes);
                    moveInto(tmp, target, bytes.length);
                } finally {
                    Files.deleteIfExists(tmp);
                }
                return target;
            }
        }
        throw new IOException("native archive has no entry " + entryName);
    }

    private static void moveInto(Path tmp, Path target, int length) throws IOException {
        try {
            Files.move(tmp, target, StandardCopyOption.ATOMIC_MOVE);
        } catch (IOException e) {
            // Another process may have won the race; accept its file when it is the expected size.
            if (!hasLength(target, length)) {
                throw e;
            }
        }
    }

    private static boolean hasLength(Path file, int length) throws IOException {
        return Files.isRegularFile(file) && Files.size(file) == length;
    }

    private static String hash16(byte[] archive) {
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(archive);
            return HexFormat.of().formatHex(digest, 0, 8);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 is required on every JVM", e);
        }
    }
}
