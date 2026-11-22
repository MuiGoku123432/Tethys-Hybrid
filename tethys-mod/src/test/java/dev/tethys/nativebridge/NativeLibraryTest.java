package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.FileTime;
import java.time.Instant;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.stream.Stream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import net.jpountz.lz4.LZ4FrameOutputStream;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class NativeLibraryTest {
    private static final byte[] LINUX = "linux-bytes".getBytes(StandardCharsets.UTF_8);
    private static final byte[] MACOS = "macos-bytes-longer".getBytes(StandardCharsets.UTF_8);
    private static final byte[] EVIL = "evil".getBytes(StandardCharsets.UTF_8);

    @TempDir
    Path tmp;

    private static byte[] archive(Map<String, byte[]> entries) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(new LZ4FrameOutputStream(out))) {
            for (Map.Entry<String, byte[]> e : entries.entrySet()) {
                zip.putNextEntry(new ZipEntry(e.getKey()));
                zip.write(e.getValue());
                zip.closeEntry();
            }
        }
        return out.toByteArray();
    }

    private static byte[] sampleArchive() throws IOException {
        Map<String, byte[]> entries = new LinkedHashMap<>();
        entries.put("../evil.so", EVIL);
        entries.put("tethys_x86_64_linux.so", LINUX);
        entries.put("tethys_aarch64_macos.dylib", MACOS);
        return archive(entries);
    }

    @Test
    void extractWritesOnlyTheRequestedEntry() throws IOException {
        Path root = tmp.resolve("natives");
        Path target = NativeLibrary.extract(sampleArchive(), root, "tethys_aarch64_macos.dylib");

        assertEquals("tethys_aarch64_macos.dylib", target.getFileName().toString());
        assertEquals(root, target.getParent().getParent());
        assertEquals(16, target.getParent().getFileName().toString().length());
        assertArrayEquals(MACOS, Files.readAllBytes(target));
        try (Stream<Path> siblings = Files.list(target.getParent())) {
            assertEquals(1, siblings.count());
        }
        try (Stream<Path> all = Files.walk(tmp)) {
            assertFalse(all.anyMatch(p -> p.getFileName().toString().equals("evil.so")));
        }
    }

    @Test
    void entryNameFollowsSable() {
        assertEquals("tethys_aarch64_macos.dylib", NativeLibrary.entryName("Mac OS X", "aarch64"));
        assertEquals("tethys_x86_64_linux.so", NativeLibrary.entryName("Linux", "amd64"));
        assertEquals("tethys_aarch64_windows.dll", NativeLibrary.entryName("Windows 11", "aarch64"));
        assertEquals("tethys_x86_64_linux.so", NativeLibrary.entryName("Linux", "x86_64"));
    }

    @Test
    void secondExtractReusesTheFile() throws IOException {
        Path root = tmp.resolve("natives");
        byte[] archive = sampleArchive();
        Path first = NativeLibrary.extract(archive, root, "tethys_aarch64_macos.dylib");
        FileTime past = FileTime.from(Instant.parse("2020-01-01T00:00:00Z"));
        Files.setLastModifiedTime(first, past);

        Path second = NativeLibrary.extract(archive, root, "tethys_aarch64_macos.dylib");

        assertEquals(first, second);
        assertEquals(past, Files.getLastModifiedTime(second));
    }

    @Test
    void missingEntryIsAnIOException() throws IOException {
        IOException e = assertThrows(IOException.class,
                () -> NativeLibrary.extract(sampleArchive(), tmp.resolve("natives"), "tethys_x86_64_windows.dll"));
        assertTrue(e.getMessage().contains("tethys_x86_64_windows.dll"));
    }
}
