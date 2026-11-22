package dev.tethys.nativebridge;

/**
 * Thrown when Rust code panicked inside a native export. The panic is caught at the boundary,
 * so the JVM keeps running; the message carries the panic text prefixed with "rust panic: ".
 */
public final class TethysPanicException extends RuntimeException {
    private static final long serialVersionUID = 1L;

    /** Called by the native error policy through {@code ThrowNew}. */
    public TethysPanicException(String message) {
        super(message);
    }
}
