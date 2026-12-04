#pragma once

#include <ntddk.h>
#include <ntddser.h>
#include <usb.h>
#include <usbdlib.h>
#include <wdf.h>
#include <wdfusb.h>

#define PL2303_COM_NAME L"\\DosDevices\\COM99"
#define PL2303_EP_OUT 0x02
#define PL2303_EP_IN 0x83
#define PL2303_USB_TIMEOUT_MS 1000

DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD Pl2303EvtDeviceAdd;
EVT_WDF_DEVICE_PREPARE_HARDWARE Pl2303EvtPrepareHardware;
EVT_WDF_DEVICE_RELEASE_HARDWARE Pl2303EvtReleaseHardware;

typedef struct _PL2303_CONTEXT {
    WDFUSBDEVICE UsbDevice;
    WDFUSBPIPE BulkIn;
    WDFUSBPIPE BulkOut;
    ULONG BaudRate;
    SERIAL_LINE_CONTROL LineControl;
    SERIAL_TIMEOUTS Timeouts;
    BOOLEAN Dtr;
    BOOLEAN Rts;
} PL2303_CONTEXT, *PPL2303_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(PL2303_CONTEXT, Pl2303GetContext);

EVT_WDF_IO_QUEUE_IO_READ Pl2303EvtIoRead;
EVT_WDF_IO_QUEUE_IO_WRITE Pl2303EvtIoWrite;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL Pl2303EvtIoDeviceControl;
EVT_WDF_REQUEST_COMPLETION_ROUTINE Pl2303EvtUsbRequestComplete;

