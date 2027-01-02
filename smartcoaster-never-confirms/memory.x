/* The same place as the application. See the warning in its memory.x */
INCLUDE "memory_common.x"

MEMORY
{
    FLASH : ORIGIN = _bootloader_active_partition_start, LENGTH = _bootloader_active_partition_size
    RAM   : ORIGIN = _ram_start,                         LENGTH = _ram_size
}
