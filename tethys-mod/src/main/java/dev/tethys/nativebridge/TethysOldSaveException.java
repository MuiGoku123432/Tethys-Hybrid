package dev.tethys.nativebridge;

/**
 * Thrown when the save was made by the per-continent version of Tethys: its {@code world.pin} names
 * the old layout, so this version refuses to open it and leaves the save as it is.
 */
public final class TethysOldSaveException extends TethysEngineException {
    private static final long serialVersionUID = 1L;

    /** Called by the native error policy through {@code ThrowNew}. */
    public TethysOldSaveException(String message) {
        super(message);
    }
}
