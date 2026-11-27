class zcl_demo definition public create public.
public section.
methods run importing iv_id type i.
endclass.

class zcl_demo implementation.
method run.
data lv_text type string.
lv_text   =   'Hello. World'.
write   lv_text.
endmethod.
endclass.

form check_input using pv_value type i.
if pv_value > 10.
message 'too big' type 'E'.
endif.
endform.
