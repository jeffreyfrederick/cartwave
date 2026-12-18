; Test Cart: a small NES program that plays Cartwave's "For a game" export, the way a
; homebrew game would. Written for Cartwave's own tests (crates/ui/tests/test_cart.rs);
; no third-party code.
;
;   Left / Right   pick a song (the screen shows its number, 01 first)
;   A              play it (cw_start, then cw_update in every NMI)
;   B              stop (cw_start with CW_STOP)
;
; Assemble it next to an export (cartwave.inc and font.chr in the same folder):
;   ca65 main.s -o main.o                  (NROM, mapper 0: a 2A03 export)
;   ca65 -D VRC6=1 main.s -o main.o        (mapper 24: a VRC6 export)
; and link it after the export's objects with layout_a.cfg or layout_b.cfg (README.md).
;
; SPDX-License-Identifier: Zlib
; Copyright (c) 2026 Jeffrey Scott Frederick

.setcpu "6502"
.include "cartwave.inc"

.ifndef VRC6
VRC6 = 0
.endif

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007
DMC_FREQ  = $4010
JOYPAD1   = $4016
APU_FRAME = $4017

; The pad as read here, A first: bit 7 = A, 6 = B, 5 = Select, 4 = Start,
; 3 = Up, 2 = Down, 1 = Left, 0 = Right.
PAD_A     = $80
PAD_B     = $40
PAD_LEFT  = $02
PAD_RIGHT = $01

; Where the screen's words go (nametable 0).
SONG_AT   = $2190            ; row 12, column 16: the song number, two digits
STATE_AT  = $21F0            ; row 15, column 16: PLAYING or STOPPED

; ---------------------------------------------------------------------------
.segment "HEADER"
; NES 2.0: 2 x 16 KB of code, 1 x 8 KB of tiles, horizontal mirroring, NTSC.
        .byte "NES", $1A, 2, 1
.if VRC6
        .byte $80, $18       ; mapper 24 (VRC6 as in mapper 24)
.else
        .byte $00, $08       ; mapper 0 (NROM)
.endif
        .byte 0, 0, 0, 0, 0, 0, 0, 0

; ---------------------------------------------------------------------------
.segment "ZEROPAGE"
song:     .res 1             ; the song picked (0 = the first)
pad:      .res 1             ; the buttons held this frame
pad_last: .res 1             ; and last frame
playing:  .res 1             ; 1 while a song plays
dirty:    .res 1             ; 1: the next NMI redraws the number and the state
ptr:      .res 2

; ---------------------------------------------------------------------------
.segment "CODE"

reset:
        sei
        cld
        ldx #$40
        stx APU_FRAME        ; no frame IRQ
        ldx #$FF
        txs
        inx
        stx PPUCTRL          ; NMI off
        stx PPUMASK          ; picture off
        stx DMC_FREQ         ; no DMC IRQ
.if VRC6
        ; The banks are unknown at power-up and this code is in the fixed bank
        ; ($E000-$FFFF): $8000-$BFFF = the first 16 KB, $C000-$DFFF = the next 8 KB.
        lda #$00
        sta $8000
        lda #$02
        sta $C000
        stx $9003            ; the VRC6's frequency control: normal
.endif
        bit PPUSTATUS
@vblank1:
        bit PPUSTATUS
        bpl @vblank1
        txa                  ; clear all RAM (the player's too)
@clear:
        sta $0000,x
        sta $0100,x
        sta $0200,x
        sta $0300,x
        sta $0400,x
        sta $0500,x
        sta $0600,x
        sta $0700,x
        inx
        bne @clear
@vblank2:
        bit PPUSTATUS
        bpl @vblank2

        ; Rendering is off: the palette, an empty nametable 0, then the words.
        lda #$3F
        sta PPUADDR
        stx PPUADDR
@pal:
        lda palette,x
        sta PPUDATA
        inx
        cpx #4
        bne @pal
        lda #$20
        sta PPUADDR
        lda #$00
        sta PPUADDR
        ldy #4
        tax
@cls:
        sta PPUDATA
        inx
        bne @cls
        dey
        bne @cls
        lda #<words
        sta ptr
        lda #>words
        sta ptr+1
@run:                        ; runs: address (high, low), length, bytes; $FF ends
        ldy #0
        lda (ptr),y
        bmi @drawn
        sta PPUADDR
        iny
        lda (ptr),y
        sta PPUADDR
        iny
        lda (ptr),y
        tax
@copy:
        iny
        lda (ptr),y
        sta PPUDATA
        dex
        bne @copy
        iny
        tya
        clc
        adc ptr
        sta ptr
        bcc @run
        inc ptr+1
        bne @run
@drawn:
        ; Silent until A: the export's own stop (its RAM is cleared above too).
        lda #CW_STOP
        ldx #0
        jsr cw_start
        lda #1
        sta dirty
        lda #$80
        sta PPUCTRL          ; NMI on; the first NMI turns the picture on
@forever:
        jmp @forever

; ---------------------------------------------------------------------------
nmi:
        pha
        txa
        pha
        tya
        pha
        ; The screen first, while the PPU is in vblank.
        lda dirty
        beq @shown
        bit PPUSTATUS
        lda #>SONG_AT
        sta PPUADDR
        lda #<SONG_AT
        sta PPUADDR
        lda song             ; song + 1 as two digits
        clc
        adc #1
        ldx #'0'
@tens:
        cmp #10
        bcc @ones
        sbc #10
        inx
        bne @tens
@ones:
        stx PPUDATA
        ora #'0'
        sta PPUDATA
        lda #>STATE_AT
        sta PPUADDR
        lda #<STATE_AT
        sta PPUADDR
        ldy #0
        lda playing
        bne @state
        ldy #7
@state:
        ldx #7
@letter:
        lda states,y
        sta PPUDATA
        iny
        dex
        bne @letter
        stx PPUSCROLL
        stx PPUSCROLL
        stx dirty
        lda #$80
        sta PPUCTRL
        lda #$0A             ; the background on
        sta PPUMASK
@shown:
        jsr read_pad
        lda pad_last         ; a press: down now, up last frame
        eor #$FF
        and pad
        ldx pad
        stx pad_last
        tay
        and #PAD_RIGHT
        beq @not_right
        inc song
        lda song
        cmp #CW_SONGS
        bcc @picked
        lda #0
        sta song
        beq @picked
@not_right:
        tya
        and #PAD_LEFT
        beq @not_left
        dec song
        bpl @picked
        lda #CW_SONGS-1
        sta song
@picked:
        lda #1
        sta dirty
@not_left:
        tya
        and #PAD_B
        beq @not_b
        lda #CW_STOP         ; stop: every voice silent
        ldx #0
        jsr cw_start
        lda #0
        sta playing
        lda #1
        sta dirty
        bne @done
@not_b:
        tya
        and #PAD_A
        beq @update
        ; Play: cw_start here in the NMI (never from the main loop as well), then this
        ; frame's cw_update, as the export's README asks.
        lda song
        ldx #0
        jsr cw_start
        lda #1
        sta playing
        sta dirty
@update:
        jsr cw_update
@done:
        pla
        tay
        pla
        tax
        pla
irq:
        rti

; read_pad: the pad into `pad`, read until two reads agree (a DMC fetch can
; corrupt a read: NESdev "DMA", the controller read).
read_pad:
        jsr read_once
@again:
        lda pad
        pha
        jsr read_once
        pla
        cmp pad
        bne @again
        rts

read_once:
        lda #1
        sta JOYPAD1
        lda #0
        sta JOYPAD1
        ldx #8
@bit:
        lda JOYPAD1
        lsr a
        rol pad
        dex
        bne @bit
        rts

; ---------------------------------------------------------------------------
.segment "RODATA"
palette:
        .byte $0F, $20, $2D, $28  ; black, white, grey, yellow
.macro text addr, str
        .byte >(addr), <(addr), .strlen(str), str
.endmacro
words:
        text $20AC, "TEST CART"
        text $218A, "SONG"
        text $21EA, "STATE"
        text $2285, "LEFT RIGHT  A PLAY  B STOP"
        .byte $FF
states:
        .byte "PLAYINGSTOPPED"

.segment "VECTORS"
        .word nmi, reset, irq

.segment "CHARS"
        .incbin "font.chr"
