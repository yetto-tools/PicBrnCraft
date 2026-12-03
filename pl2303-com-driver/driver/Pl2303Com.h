#pragma once

#include <ntddk.h>
#include <usb.h>
#include <usbdlib.h>
#include <wdf.h>
#include <wdfusb.h>

DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD Pl2303EvtDeviceAdd;
EVT_WDF_DEVICE_PREPARE_HARDWARE Pl2303EvtPrepareHardware;
EVT_WDF_DEVICE_RELEASE_HARDWARE Pl2303EvtReleaseHardware;

typedef struct _PL2303_CONTEXT {
    WDFUSBDEVICE UsbDevice;
    WDFUSBPIPE BulkIn;
    WDFUSBPIPE BulkOut;
} PL2303_CONTEXT, *PPL2303_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(PL2303_CONTEXT, Pl2303GetContext);
